//! Provedor de podcasts (fase 3, parte 5): os programas pela API pública da Apple (a busca do iTunes e as paradas,
//! sem chave) e os episódios pelo feed RSS de cada programa, que é aberto (o id do programa é o endereço do feed).
//!
//! - Busca, Início (os mais ouvidos no Brasil e nos Estados Unidos) e a página do programa (os episódios, do mais
//!   novo, com a data e a duração).
//! - Tocar: o arquivo do episódio, como uma faixa. O Player não pré-analisa um episódio longo (passa de 20 min).
//!
//! `provedor-podcasts --teste "<busca>"` mostra os programas e os episódios do primeiro, sem o Player.

mod conversao;

use conversao::SERVICO;
use provedores::{
    Apresentacao, Capacidade, Causa, CorpoDaResposta, CorpoDoPedido, Fonte, Identidade, Item, Prateleira, Servico,
    VERSAO_DO_PROTOCOLO, servir,
};
use serde_json::Value;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

/// Um agente genérico (nada da pessoa vai junto).
const AGENTE: &str = "Player/0.1";
/// O maior feed lido (há programas com milhares de episódios num feed de vários MB).
const MAXIMO_DO_FEED: u64 = 32 * 1024 * 1024;
/// As paradas do Início: o título e o país da Apple.
const PARADAS: [(&str, &str); 2] = [("Mais ouvidos no Brasil", "br"), ("Mais ouvidos nos Estados Unidos", "us")];

struct Podcasts {
    agente: ureq::Agent,
}

fn erro_de(e: &str) -> CorpoDaResposta {
    CorpoDaResposta::erro_com(Causa::Rede, e.to_string())
}

impl Podcasts {
    fn novo() -> Result<Self, String> {
        let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
        let agente = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(15))
            .user_agent(AGENTE)
            .tls_connector(Arc::new(tls))
            .build();
        Ok(Self { agente })
    }

    fn texto(&self, url: &str, consulta: &[(&str, &str)], maximo: u64) -> Result<String, String> {
        let mut pedido = self.agente.get(url);
        for (k, v) in consulta {
            pedido = pedido.query(k, v);
        }
        let resposta = pedido.call().map_err(|e| format!("o servidor do podcast não respondeu ({e})"))?;
        let mut s = String::new();
        resposta.into_reader().take(maximo).read_to_string(&mut s).map_err(|e| e.to_string())?;
        Ok(s)
    }

    fn json(&self, url: &str, consulta: &[(&str, &str)]) -> Result<Value, String> {
        serde_json::from_str(&self.texto(url, consulta, 8 * 1024 * 1024)?).map_err(|e| e.to_string())
    }

    fn buscar(&self, texto: &str, limite: u32) -> CorpoDaResposta {
        let limite = limite.clamp(1, 50).to_string();
        let consulta = [("media", "podcast"), ("term", texto), ("limit", limite.as_str()), ("country", "BR")];
        match self.json("https://itunes.apple.com/search", &consulta) {
            Ok(v) => CorpoDaResposta::itens(conversao::programas(&v)),
            Err(e) => erro_de(&e),
        }
    }

    /// Uma parada da Apple: os ids na ordem dela e, numa consulta só, os programas com o feed de cada um.
    fn parada(&self, pais: &str) -> Result<Vec<Item>, String> {
        let v = self
            .json(&format!("https://rss.applemarketingtools.com/api/v2/{pais}/podcasts/top/25/podcasts.json"), &[])?;
        let ids = conversao::ids_da_parada(&v);
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let juntos = ids.join(",");
        let consulta = self.json("https://itunes.apple.com/lookup", &[("id", juntos.as_str()), ("country", pais)])?;
        Ok(conversao::na_ordem(&consulta, &ids))
    }

    fn inicio(&self) -> CorpoDaResposta {
        let respostas: Vec<(&str, Result<Vec<Item>, String>)> = std::thread::scope(|s| {
            let fios: Vec<_> =
                PARADAS.iter().map(|(titulo, pais)| (*titulo, s.spawn(move || self.parada(pais)))).collect();
            fios.into_iter()
                .map(|(t, f)| (t, f.join().unwrap_or_else(|_| Err("o pedido parou no meio".into()))))
                .collect()
        });
        let mut erro = None;
        let prateleiras: Vec<Prateleira> = respostas
            .into_iter()
            .filter_map(|(titulo, r)| match r {
                Ok(itens) if !itens.is_empty() => {
                    Some(Prateleira { titulo: titulo.into(), itens, ..Prateleira::default() })
                }
                Ok(_) => None,
                Err(e) => {
                    erro.get_or_insert(e);
                    None
                }
            })
            .collect();
        match (prateleiras.is_empty(), erro) {
            (true, Some(e)) => erro_de(&e),
            _ => CorpoDaResposta::Prateleiras { prateleiras },
        }
    }

    /// A página do programa: o feed dele.
    fn programa(&self, feed: &str) -> CorpoDaResposta {
        if !feed.starts_with("http") {
            return CorpoDaResposta::erro_com(Causa::Indisponivel, "este podcast não tem um feed");
        }
        let xml = match self.texto(feed, &[], MAXIMO_DO_FEED) {
            Ok(x) => x,
            Err(e) => return erro_de(&e),
        };
        match conversao::feed(&xml, feed) {
            Ok((detalhe, episodios)) => CorpoDaResposta::Itens {
                itens: episodios.into_iter().map(Item::Faixa).collect(),
                detalhe: Some(Box::new(detalhe)),
            },
            Err(e) => CorpoDaResposta::erro_com(Causa::Quebrado, e),
        }
    }

    /// O episódio: o id é o endereço do arquivo de áudio.
    fn resolver(id: &str) -> CorpoDaResposta {
        if !id.starts_with("http") {
            return CorpoDaResposta::erro_com(Causa::Indisponivel, "este episódio não tem arquivo de áudio");
        }
        CorpoDaResposta::Fonte(Fonte::Endereco {
            url: id.to_string(),
            cabecalhos: Vec::new(),
            formato: Some(conversao::formato(id).into()),
            duracao_s: None,
            partes: Vec::new(),
            ao_vivo: false,
        })
    }
}

impl Servico for Podcasts {
    fn apresentacao(&self) -> Apresentacao {
        Apresentacao {
            nome: "Podcasts".into(),
            servico: SERVICO.into(),
            versao: env!("CARGO_PKG_VERSION").into(),
            protocolo: VERSAO_DO_PROTOCOLO,
            capacidades: vec![
                Capacidade::Busca,
                Capacidade::Inicio,
                Capacidade::Playlists,
                Capacidade::Podcast,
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
            CorpoDoPedido::Buscar { texto, limite } => self.buscar(&texto, limite),
            CorpoDoPedido::Inicio => self.inicio(),
            CorpoDoPedido::Playlist { playlist } => self.programa(&playlist),
            CorpoDoPedido::Resolver { faixa } => Self::resolver(&faixa),
            outro => CorpoDaResposta::erro(format!("o provedor de podcasts não sabe responder {outro:?}")),
        }
    }
}

fn main() {
    let mut podcasts = match Podcasts::novo() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("o provedor de podcasts não abriu: {e}");
            std::process::exit(1);
        }
    };
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--teste") {
        let texto = args.get(i + 1).map_or("nerdcast", String::as_str);
        let CorpoDaResposta::Itens { itens, .. } = podcasts.buscar(texto, 5) else { return println!("a busca falhou") };
        for i in &itens {
            if let Item::Playlist(p) = i {
                println!("{}  {} ({:?} episódios)", p.id, p.titulo, p.quantas);
            }
        }
        if let Some(Item::Playlist(p)) = itens.first() {
            match podcasts.programa(&p.id) {
                CorpoDaResposta::Itens { itens, .. } => {
                    for f in itens.iter().filter_map(Item::faixa).take(3) {
                        println!("  {:?}  {}  ({:?} s)", f.data, f.titulo, f.duracao_s);
                    }
                    println!("  {} episódios lidos do feed", itens.len());
                }
                outra => println!("o programa não abriu: {outra:?}"),
            }
        }
        return;
    }
    if let Err(e) = servir(std::io::stdin().lock(), std::io::stdout(), &mut podcasts) {
        eprintln!("podcasts: {e}");
    }
}
