//! Provedor do SoundCloud (fase 3, parte 3): conversa com o Player pelo protocolo de provedores e com o SoundCloud
//! pela API v2 do site, com o `client_id` público dele (como o yt-dlp).
//!
//! - Busca, Início (as seleções do SoundCloud), álbuns, playlists (também as do sistema), artistas e o rádio (as
//!   relacionadas de uma faixa).
//! - O áudio: quase todas as faixas só têm HLS (AAC em pedaços de MP4, sem cifra). O provedor lê a lista, pede o
//!   tamanho de cada pedaço e manda as partes; o Player as lê como um arquivo só. Faixa com cifra (DRM) ou que é só a
//!   prévia de 30 s (SoundCloud Go+) não toca.
//!
//! `provedor-soundcloud --teste "<busca>"` mostra os resultados e resolve a primeira faixa, sem o Player.

mod api;
mod conversao;

use api::{Api, Falha};
use conversao::{Escolha, NaoToca, SERVICO};
use provedores::{
    Apresentacao, Capacidade, Causa, CorpoDaResposta, CorpoDoPedido, Detalhe, Faixa, Fonte, Identidade, Item, Parte,
    Servico, VERSAO_DO_PROTOCOLO, servir,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// As faixas que vêm só com o id são pedidas completas, até tantas por vez.
const IDS_POR_PEDIDO: usize = 50;
/// Quantos tamanhos de pedaço são pedidos ao mesmo tempo.
const TAMANHOS_POR_VEZ: usize = 8;

struct SoundCloud {
    api: Api,
}

fn erro_de(f: &Falha) -> CorpoDaResposta {
    CorpoDaResposta::Erro { mensagem: f.to_string(), causa: f.causa() }
}

fn itens_ou_erro(r: Result<Vec<Item>, Falha>) -> CorpoDaResposta {
    r.map_or_else(|f| erro_de(&f), CorpoDaResposta::itens)
}

fn com_detalhe(r: Result<(Vec<Item>, Detalhe), Falha>) -> CorpoDaResposta {
    match r {
        Ok((itens, d)) => CorpoDaResposta::Itens { itens, detalhe: Some(Box::new(d)) },
        Err(f) => erro_de(&f),
    }
}

impl SoundCloud {
    /// A busca: a mista (que traz o melhor primeiro: faixas, perfis e listas) e a de faixas, sem repetir.
    fn buscar(&self, texto: &str, limite: u32) -> Result<Vec<Item>, Falha> {
        let limite = limite.clamp(1, 50).to_string();
        let mista = self.api.json("/search", &[("q", texto), ("limit", &limite)]);
        let faixas = self.api.json("/search/tracks", &[("q", texto), ("limit", &limite)]);
        if let (Err(f), Err(_)) = (&mista, &faixas) {
            return Err(f.clone());
        }
        let mut vistos = HashSet::new();
        Ok([mista, faixas]
            .into_iter()
            .flatten()
            .flat_map(|v| conversao::itens(&v))
            .filter(|i| vistos.insert(chave(i)))
            .collect())
    }

    fn inicio(&self) -> Result<Vec<provedores::Prateleira>, Falha> {
        self.api.json("/mixed-selections", &[("limit", "10")]).map(|v| conversao::prateleiras(&v))
    }

    /// As faixas de uma lista, completas e na ordem dela: as que vieram só com o id são pedidas aos 50.
    fn completar(&self, todas: &[Value], faltam: &[String]) -> Vec<Faixa> {
        let mut completas: HashMap<String, Value> = HashMap::new();
        for grupo in faltam.chunks(IDS_POR_PEDIDO) {
            let ids = grupo.join(",");
            if let Ok(Value::Array(lista)) = self.api.json("/tracks", &[("ids", &ids)]) {
                for t in lista {
                    if let Some(id) = conversao::id_de(&t) {
                        completas.insert(id, t);
                    }
                }
            }
        }
        todas
            .iter()
            .filter_map(|t| {
                let id = conversao::id_de(t)?;
                conversao::faixa(t).or_else(|| completas.get(&id).and_then(conversao::faixa))
            })
            .collect()
    }

    /// Um álbum ou uma playlist (as do sistema, do Início, têm o `urn` como id).
    fn lista(&self, id: &str) -> Result<(Vec<Item>, Detalhe), Falha> {
        let p = if id.starts_with("soundcloud:") {
            self.api.json(&format!("/system-playlists/{id}"), &[])?
        } else {
            self.api.json(&format!("/playlists/{id}"), &[])?
        };
        let (faltam, todas) = conversao::faixas_da_lista(&p);
        let faixas = self.completar(&todas, &faltam);
        let mut detalhe = conversao::detalhe_da_lista(&p, faixas.len());
        // O álbum: as faixas levam o nome e o id dele.
        if let Some(Item::Album(a)) = &detalhe.item {
            let (nome, album_id) = (a.titulo.clone(), a.id.clone());
            let itens = faixas
                .into_iter()
                .map(|mut f| {
                    f.album = Some(nome.clone());
                    f.album_id = Some(album_id.clone());
                    Item::Faixa(f)
                })
                .collect();
            return Ok((itens, detalhe));
        }
        detalhe.total = detalhe.total.or(Some(faixas.len() as u32));
        Ok((faixas.into_iter().map(Item::Faixa).collect(), detalhe))
    }

    /// Um artista: as faixas mais tocadas e os álbuns.
    fn artista(&self, id: &str) -> Result<(Vec<Item>, Detalhe), Falha> {
        let u = self.api.json(&format!("/users/{id}"), &[])?;
        let mut itens: Vec<Item> = self
            .api
            .json(&format!("/users/{id}/toptracks"), &[("limit", "20")])
            .map(|v| conversao::itens(&v))
            .unwrap_or_default();
        if let Ok(v) = self.api.json(&format!("/users/{id}/albums"), &[("limit", "50")]) {
            itens.extend(conversao::itens(&v));
        }
        Ok((itens, conversao::detalhe_do_artista(&u)))
    }

    /// O rádio: as relacionadas de uma faixa (de um artista, as da faixa mais tocada dele), sem a semente.
    fn radio(&self, faixa: Option<&str>, artista: Option<&str>) -> Result<Vec<Item>, Falha> {
        let semente = match (faixa, artista) {
            (Some(f), _) => f.to_string(),
            (None, Some(a)) => {
                let top = self.api.json(&format!("/users/{a}/toptracks"), &[("limit", "1")])?;
                conversao::itens(&top)
                    .into_iter()
                    .find_map(|i| i.faixa().map(|f| f.id.clone()))
                    .ok_or_else(|| Falha::Resposta("este artista não tem faixas".into()))?
            }
            (None, None) => return Err(Falha::Resposta("o rádio precisa de uma faixa ou de um artista".into())),
        };
        let v = self.api.json(&format!("/tracks/{semente}/related"), &[("limit", "50")])?;
        Ok(conversao::itens(&v).into_iter().filter(|i| i.faixa().is_some_and(|f| f.id != semente)).collect())
    }

    /// Como tocar uma faixa: o MP3 inteiro, ou as partes do HLS sem cifra com o tamanho de cada uma.
    fn resolver(&self, id: &str) -> CorpoDaResposta {
        let t = match self.api.json(&format!("/tracks/{id}"), &[]) {
            Ok(t) => t,
            Err(f) => return erro_de(&f),
        };
        let duracao_s = conversao::faixa(&t).and_then(|f| f.duracao_s);
        let escolha = match conversao::escolher(&t) {
            Ok(e) => e,
            Err(n) => {
                let mensagem = match n {
                    NaoToca::Previa => "o SoundCloud só deixa ouvir 30 s desta faixa (é do SoundCloud Go+)",
                    NaoToca::Bloqueada => "o SoundCloud não deixa tocar esta faixa aqui",
                    NaoToca::Cifrada => "esta faixa só vem cifrada, e o Player não decifra áudio",
                };
                return CorpoDaResposta::erro_com(Causa::Indisponivel, mensagem);
            }
        };
        let autorizacao = conversao::id_de(&t).and(t.get("track_authorization").and_then(Value::as_str)).unwrap_or("");
        let (transcoding, formato, hls) = match &escolha {
            Escolha::Hls { url, formato } => (url, *formato, true),
            Escolha::Progressivo { url, formato } => (url, *formato, false),
        };
        let endereco = match self.api.json_de(transcoding, &[("track_authorization", autorizacao)]) {
            Ok(v) => v.get("url").and_then(Value::as_str).map(str::to_string),
            Err(f) => return erro_de(&f),
        };
        let Some(endereco) = endereco else {
            return CorpoDaResposta::erro_com(Causa::Quebrado, "o SoundCloud não mandou o endereço do áudio");
        };
        let partes = if hls {
            match self.partes(&endereco) {
                Ok(p) => p,
                Err(f) => return erro_de(&f),
            }
        } else {
            Vec::new()
        };
        CorpoDaResposta::Fonte(Fonte::Endereco {
            url: endereco,
            cabecalhos: Vec::new(),
            formato: Some(formato.into()),
            duracao_s,
            partes,
            ao_vivo: false,
        })
    }

    /// As partes de uma lista HLS com o tamanho de cada uma (os tamanhos, [`TAMANHOS_POR_VEZ`] ao mesmo tempo).
    fn partes(&self, lista: &str) -> Result<Vec<Parte>, Falha> {
        let texto = self.api.texto(lista)?;
        let enderecos = conversao::partes_do_hls(&texto)
            .ok_or_else(|| Falha::Resposta("a lista do áudio vem cifrada ou vazia".into()))?;
        let mut partes = Vec::with_capacity(enderecos.len());
        for grupo in enderecos.chunks(TAMANHOS_POR_VEZ) {
            let tamanhos: Vec<Result<u64, Falha>> = std::thread::scope(|s| {
                let fios: Vec<_> = grupo.iter().map(|u| s.spawn(|| self.api.tamanho(u))).collect();
                fios.into_iter()
                    .map(|f| f.join().unwrap_or_else(|_| Err(Falha::Resposta("o pedido parou no meio".into()))))
                    .collect()
            });
            for (url, tamanho) in grupo.iter().zip(tamanhos) {
                partes.push(Parte { url: url.clone(), tamanho: tamanho? });
            }
        }
        Ok(partes)
    }
}

/// O tipo e o id de um item, para não repetir na busca.
fn chave(i: &Item) -> String {
    match i {
        Item::Faixa(f) => format!("f:{}", f.id),
        Item::Album(a) => format!("a:{}", a.id),
        Item::Artista(a) => format!("u:{}", a.id),
        Item::Playlist(p) => format!("p:{}", p.id),
    }
}

impl Servico for SoundCloud {
    fn apresentacao(&self) -> Apresentacao {
        Apresentacao {
            nome: "SoundCloud".into(),
            servico: SERVICO.into(),
            versao: env!("CARGO_PKG_VERSION").into(),
            protocolo: VERSAO_DO_PROTOCOLO,
            capacidades: vec![
                Capacidade::Busca,
                Capacidade::Inicio,
                Capacidade::Album,
                Capacidade::Artista,
                Capacidade::Playlists,
                Capacidade::Radio,
                Capacidade::Audio,
            ],
            identidade: Some(Identidade {
                cor: Some(conversao::COR.into()),
                logo: Some(include_str!("logo.svg").into()),
            }),
            conta: None,
        }
    }

    fn atender(&mut self, pedido: CorpoDoPedido) -> CorpoDaResposta {
        match pedido {
            CorpoDoPedido::Buscar { texto, limite } => itens_ou_erro(self.buscar(&texto, limite)),
            CorpoDoPedido::Inicio => match self.inicio() {
                Ok(prateleiras) => CorpoDaResposta::Prateleiras { prateleiras },
                Err(f) => erro_de(&f),
            },
            CorpoDoPedido::Album { album: id } | CorpoDoPedido::Playlist { playlist: id } => {
                com_detalhe(self.lista(&id))
            }
            CorpoDoPedido::Artista { artista } => com_detalhe(self.artista(&artista)),
            CorpoDoPedido::Radio { faixa, artista } => itens_ou_erro(self.radio(faixa.as_deref(), artista.as_deref())),
            CorpoDoPedido::Resolver { faixa } => self.resolver(&faixa),
            outro => CorpoDaResposta::erro(format!("o provedor do SoundCloud não sabe responder {outro:?}")),
        }
    }
}

/// O modo de teste: busca, mostra os resultados e resolve a primeira faixa.
fn testar(sc: &SoundCloud, texto: &str) {
    let itens = match sc.buscar(texto, 10) {
        Ok(i) => i,
        Err(f) => return println!("a busca falhou: {f}"),
    };
    for i in &itens {
        match i {
            Item::Faixa(f) => {
                println!("faixa    {}  {} — {}  ({:?} s)", f.id, f.titulo, f.artistas_juntos(), f.duracao_s)
            }
            Item::Album(a) => println!("álbum    {}  {} — {}", a.id, a.titulo, a.artistas.join(", ")),
            Item::Artista(a) => println!("artista  {}  {}", a.id, a.nome),
            Item::Playlist(p) => println!("playlist {}  {}", p.id, p.titulo),
        }
    }
    let Some(primeira) = itens.iter().find_map(Item::faixa) else { return };
    match sc.resolver(&primeira.id) {
        CorpoDaResposta::Fonte(Fonte::Endereco { formato, duracao_s, partes, .. }) => {
            let bytes: u64 = partes.iter().map(|p| p.tamanho).sum();
            println!("resolveu: {formato:?}, {duracao_s:?} s, {} partes, {bytes} bytes", partes.len());
        }
        outra => println!("não resolveu: {outra:?}"),
    }
}

fn main() {
    let sc = match Api::novo() {
        Ok(api) => SoundCloud { api },
        Err(e) => {
            eprintln!("o provedor do SoundCloud não abriu: {e}");
            std::process::exit(1);
        }
    };
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--teste") {
        testar(&sc, args.get(i + 1).map_or("hardstyle", String::as_str));
        return;
    }
    let mut sc = sc;
    if let Err(e) = servir(std::io::stdin().lock(), std::io::stdout(), &mut sc) {
        eprintln!("soundcloud: {e}");
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_busca_nao_repete_o_mesmo_item() {
        let f = Item::Faixa(Faixa { id: "1".into(), ..Faixa::default() });
        let a = Item::Artista(provedores::Artista { id: "1".into(), ..Default::default() });
        assert_ne!(chave(&f), chave(&a), "o mesmo número em tipos diferentes não é o mesmo item");
        assert_eq!(chave(&f), chave(&f.clone()));
    }
}
