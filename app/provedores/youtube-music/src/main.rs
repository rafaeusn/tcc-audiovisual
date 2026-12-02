//! Provedor do YouTube Music (F3): conversa com o Player pelo protocolo de provedores e com o YouTube Music pela
//! API interna dele (InnerTube).
//!
//! - Busca, início (mais tocadas e em alta), álbuns, artistas e playlists: pelo `rustypipe` (GPL-3.0), como o
//!   cliente web do YouTube Music.
//! - O áudio: pela rota direta ([`visionos`]), o cliente do YouTube para visionOS, sem conta, como o MixMusic e o
//!   limusic fazem. Os endereços dele tocam como vêm (sem decifrar nada e sem PO token); o áudio é o AAC (`m4a`),
//!   que o motor do Player decodifica. Nada roda código do YouTube aqui.
//!
//! `provedor-youtube-music --teste "<busca>"` mostra os resultados e o endereço da primeira faixa, para conferir
//! sem o Player.

mod conta;
mod conversao;
mod visionos;

use conversao::{album_item, artista_item, faixa, playlist_item};
use provedores::{
    Apresentacao, Capacidade, Causa, CorpoDaResposta, CorpoDoPedido, Fonte, Identidade, Item, Prateleira, Servico,
    TipoDaPrateleira, VERSAO_DO_PROTOCOLO, servir,
};
use rustypipe::client::RustyPipe;
use rustypipe::error::Error;
use std::future::Future;

/// Quanto o áudio de uma faixa pode demorar ao todo (o Player espera 20 s: o motivo tem de chegar antes).
const PRAZO_DO_AUDIO: std::time::Duration = std::time::Duration::from_secs(12);
/// Quanto cada uma das buscas de uma pesquisa pode demorar (o Player espera 20 s pela resposta inteira).
const PRAZO_DE_CADA_BUSCA: std::time::Duration = std::time::Duration::from_secs(8);

struct YoutubeMusic {
    rt: tokio::runtime::Runtime,
    rp: RustyPipe,
    direto: visionos::Direto,
    /// Para ler as legendas (o endereço que o `player` do YouTube dá).
    http: reqwest::Client,
    /// Há uma conta (um cookie guardado que ainda não foi recusado).
    dentro: bool,
    /// Por que a conta saiu ou não entrou (para a tela).
    erro_da_conta: Option<String>,
}

/// A playlist das músicas curtidas da conta (o id que o YouTube Music usa).
const CURTIDAS: &str = "LM";
/// O histórico da conta, como uma playlist da biblioteca.
const HISTORICO: &str = "historico";

/// Um item da busca principal (os perfis de usuário ficam de fora).
fn item_da_busca(i: &rustypipe::model::MusicItem) -> Option<Item> {
    use rustypipe::model::MusicItem;
    match i {
        MusicItem::Track(t) => Some(Item::Faixa(faixa(t))),
        MusicItem::Album(a) => Some(Item::Album(album_item(a))),
        MusicItem::Artist(a) => Some(Item::Artista(artista_item(a))),
        // Os podcasts ficam de fora: o `rustypipe` 0.11 não lê a página deles (nem a de música, nem a `MPSP`, nem a
        // playlist comum). Os mesmos programas chegam pelo provedor de podcasts, pelo feed RSS.
        MusicItem::Playlist(p) if p.is_podcast => None,
        MusicItem::Playlist(p) => Some(Item::Playlist(playlist_item(p))),
        MusicItem::User(_) => None,
    }
}

fn erro(e: impl std::fmt::Display) -> CorpoDaResposta {
    CorpoDaResposta::erro(e.to_string())
}

/// O erro do rustypipe, com a causa que ele deixa ver.
fn com_detalhe(itens: Vec<Item>, detalhe: provedores::Detalhe) -> CorpoDaResposta {
    CorpoDaResposta::Itens { itens, detalhe: Some(Box::new(detalhe)) }
}

fn erro_do_youtube(e: &Error) -> CorpoDaResposta {
    CorpoDaResposta::Erro { mensagem: e.to_string(), causa: causa_de(e) }
}

/// De que tipo foi o erro: a rede e o YouTube pedindo calma são passageiros; o que não existe mais é do item.
fn causa_de(e: &Error) -> Option<Causa> {
    use rustypipe::error::ExtractionError as E;
    match e {
        Error::Http(_) => Some(Causa::Rede),
        Error::HttpStatus(status, _) => visionos::falha_do_status(*status).causa,
        Error::Extraction(E::NotFound { .. } | E::Unavailable { .. }) => Some(Causa::Indisponivel),
        Error::Extraction(E::InvalidData(_)) => Some(Causa::Quebrado),
        _ => None,
    }
}

impl YoutubeMusic {
    fn novo() -> Result<Self, String> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        // O Player passa uma pasta própria para cada provedor guardar o que quiser (aqui, o cache do rustypipe).
        let mut construtor = RustyPipe::builder();
        // O cache vai cifrado (nele fica o cookie da conta), e não no arquivo de texto do `rustypipe`.
        let mut dentro = false;
        construtor = match std::env::var_os("TCCPLAYER_PROVEDOR_DADOS") {
            Some(pasta) => {
                let pasta = std::path::PathBuf::from(pasta);
                let _ = std::fs::create_dir_all(&pasta);
                let cache = conta::CacheCifrado::na_pasta(&pasta);
                dentro = cache.tem_cookie();
                // Os relatórios de erro do `rustypipe` (sem o cookie: ele o tira) ficam na pasta do provedor.
                let relatorios = rustypipe::report::FileReporter::new(pasta.join("rustypipe_reports"));
                construtor.storage(Box::new(cache)).reporter(Box::new(relatorios))
            }
            None => construtor.no_storage(),
        };
        let rp = construtor.build().map_err(|e| e.to_string())?;
        let http =
            reqwest::Client::builder().timeout(std::time::Duration::from_secs(3)).build().map_err(|e| e.to_string())?;
        Ok(Self { rt, rp, direto: visionos::Direto::novo()?, http, dentro, erro_da_conta: None })
    }

    fn esperar<T>(&self, f: impl Future<Output = T>) -> T {
        self.rt.block_on(f)
    }

    /// A busca de todos os tipos: a principal (que traz o melhor resultado primeiro) e uma por tipo, ao mesmo tempo.
    /// A que falha, ou passa de [`PRAZO_DE_CADA_BUSCA`], só fica de fora (uma lenta não segura as outras nem estoura
    /// o prazo do Player); erro só se todas falharem.
    fn buscar(&self, texto: &str, limite: u32) -> CorpoDaResposta {
        use tokio::time::timeout;
        let q = self.rp.query();
        let (principal, faixas, albuns, artistas, playlists) = self.esperar(async {
            tokio::join!(
                timeout(PRAZO_DE_CADA_BUSCA, q.music_search_main(texto)),
                timeout(PRAZO_DE_CADA_BUSCA, q.music_search_tracks(texto)),
                timeout(PRAZO_DE_CADA_BUSCA, q.music_search_albums(texto)),
                timeout(PRAZO_DE_CADA_BUSCA, q.music_search_artists(texto)),
                timeout(PRAZO_DE_CADA_BUSCA, q.music_search_playlists(texto, false)),
            )
        });
        let mut falhas = Vec::new();
        let mut causa = None;
        let mut lista = |r: Result<Result<Vec<Item>, Error>, tokio::time::error::Elapsed>| {
            let (motivo, de) = match r {
                Ok(Ok(itens)) => return itens,
                Ok(Err(e)) => (e.to_string(), causa_de(&e)),
                Err(_) => ("demorou demais".to_string(), Some(Causa::Rede)),
            };
            falhas.push(motivo);
            causa = causa.or(de);
            Vec::new()
        };
        let principal = lista(principal.map(|r| r.map(|r| r.items.items.iter().filter_map(item_da_busca).collect())));
        let por_tipo = vec![
            lista(faixas.map(|r| r.map(|r| r.items.items.iter().map(|t| Item::Faixa(faixa(t))).collect()))),
            lista(albuns.map(|r| r.map(|r| r.items.items.iter().map(|a| Item::Album(album_item(a))).collect()))),
            lista(artistas.map(|r| r.map(|r| r.items.items.iter().map(|a| Item::Artista(artista_item(a))).collect()))),
            lista(playlists.map(|r| {
                r.map(|r| {
                    r.items.items.iter().filter(|p| !p.is_podcast).map(|p| Item::Playlist(playlist_item(p))).collect()
                })
            })),
        ];
        if falhas.len() == 5 {
            return CorpoDaResposta::Erro { mensagem: falhas.join("; "), causa };
        }
        CorpoDaResposta::itens(conversao::juntar_busca(principal, por_tipo, limite as usize))
    }

    /// O início: lançamentos, clipes novos e as paradas (faixas, artistas e playlists). Cada fonte é pedida à
    /// parte; a que falha ou vem vazia só fica de fora (as paradas, por exemplo, às vezes vêm vazias).
    fn inicio(&self) -> CorpoDaResposta {
        use TipoDaPrateleira as T;
        let fileira = |titulo: &str, tipo: T, itens: Vec<Item>| Prateleira { titulo: titulo.into(), tipo, itens };
        let mut prateleiras = Vec::new();
        let mut falhas = Vec::new();
        match self.esperar(self.rp.query().music_new_albums()) {
            Ok(a) => prateleiras.push(fileira(
                "Lançamentos",
                T::Lancamentos,
                a.iter().map(|x| Item::Album(album_item(x))).collect(),
            )),
            Err(e) => falhas.push(e.to_string()),
        }
        match self.esperar(self.rp.query().music_new_videos()) {
            Ok(v) => {
                prateleiras.push(fileira("Clipes novos", T::Clipes, v.iter().map(|t| Item::Faixa(faixa(t))).collect()))
            }
            Err(e) => falhas.push(e.to_string()),
        }
        match self.esperar(self.rp.query().music_charts(None)) {
            Ok(c) => {
                let faixas = |v: &[rustypipe::model::TrackItem]| v.iter().map(|t| Item::Faixa(faixa(t))).collect();
                prateleiras.push(fileira("Mais tocadas", T::Paradas, faixas(&c.top_tracks)));
                prateleiras.push(fileira("Em alta", T::Paradas, faixas(&c.trending_tracks)));
                prateleiras.push(fileira(
                    "Artistas em alta",
                    T::Artistas,
                    c.artists.iter().map(|a| Item::Artista(artista_item(a))).collect(),
                ));
                prateleiras.push(fileira(
                    "Paradas",
                    T::Paradas,
                    c.playlists.iter().map(|p| Item::Playlist(playlist_item(p))).collect(),
                ));
            }
            Err(e) => falhas.push(e.to_string()),
        }
        prateleiras.retain(|p| !p.itens.is_empty());
        if prateleiras.is_empty() && !falhas.is_empty() {
            return erro(falhas.join("; "));
        }
        CorpoDaResposta::Prateleiras { prateleiras }
    }

    fn album(&self, id: &str) -> CorpoDaResposta {
        match self.esperar(self.rp.query().music_album(id)) {
            Ok(a) => {
                let capa = conversao::capa(&a.cover);
                let itens = a
                    .tracks
                    .iter()
                    .map(|t| {
                        let mut f = faixa(t);
                        // Dentro do álbum, as faixas vêm sem o álbum e às vezes sem capa: herdam as dele.
                        f.album.get_or_insert_with(|| a.name.clone());
                        f.album_id.get_or_insert_with(|| id.to_string());
                        if f.capa.is_none() {
                            f.capa.clone_from(&capa);
                        }
                        Item::Faixa(f)
                    })
                    .collect();
                com_detalhe(itens, conversao::detalhe_do_album(&a))
            }
            Err(e) => erro_do_youtube(&e),
        }
    }

    /// Com a conta, os pedidos que dependem dela vão com o cookie (as playlists privadas, as curtidas, o histórico).
    fn consulta(&self) -> rustypipe::client::RustyPipeQuery {
        if self.dentro { self.rp.query().authenticated() } else { self.rp.query() }
    }

    fn playlist(&mut self, id: &str) -> CorpoDaResposta {
        if id == HISTORICO {
            return self.historico();
        }
        let q = self.consulta();
        let lida = if id == CURTIDAS && self.dentro {
            self.esperar(q.music_liked_tracks())
        } else {
            self.esperar(q.music_playlist(id))
        };
        match lida {
            Ok(p) => com_detalhe(
                p.tracks.items.iter().map(|t| Item::Faixa(faixa(t))).collect(),
                conversao::detalhe_da_playlist(&p),
            ),
            Err(e) => self.erro_com_a_conta(&e),
        }
    }

    /// As músicas que a conta ouviu por último, como uma playlist.
    fn historico(&mut self) -> CorpoDaResposta {
        if !self.dentro {
            return CorpoDaResposta::erro_com(Causa::SemConta, "Entre na sua conta do YouTube Music.");
        }
        match self.esperar(self.consulta().music_history()) {
            Ok(h) => {
                let itens: Vec<Item> = h.items.iter().map(|i| Item::Faixa(faixa(&i.item))).collect();
                let detalhe = provedores::Detalhe {
                    item: Some(Item::Playlist(provedores::Playlist {
                        servico: conversao::SERVICO.into(),
                        id: HISTORICO.into(),
                        titulo: "Histórico".into(),
                        ..Default::default()
                    })),
                    total: Some(itens.len() as u32),
                    ..Default::default()
                };
                com_detalhe(itens, detalhe)
            }
            Err(e) => self.erro_com_a_conta(&e),
        }
    }

    /// A biblioteca da conta: as curtidas e o histórico primeiro, depois as playlists, os álbuns e os artistas salvos.
    fn biblioteca(&mut self) -> CorpoDaResposta {
        if !self.dentro {
            return CorpoDaResposta::erro_com(Causa::SemConta, "Entre na sua conta do YouTube Music.");
        }
        let q = self.consulta();
        let (playlists, albuns, artistas) = self.esperar(async {
            tokio::join!(q.music_saved_playlists(), q.music_saved_albums(), q.music_saved_artists())
        });
        if let (Err(e), Err(_), Err(_)) = (&playlists, &albuns, &artistas) {
            return self.erro_com_a_conta(e);
        }
        let fixa = |id: &str, titulo: &str| {
            Item::Playlist(provedores::Playlist {
                servico: conversao::SERVICO.into(),
                id: id.into(),
                titulo: titulo.into(),
                ..Default::default()
            })
        };
        let mut itens = vec![fixa(CURTIDAS, "Músicas curtidas"), fixa(HISTORICO, "Histórico")];
        if let Ok(p) = playlists {
            itens.extend(p.items.iter().filter(|p| p.id != CURTIDAS).map(|p| Item::Playlist(playlist_item(p))));
        }
        if let Ok(a) = albuns {
            itens.extend(a.items.iter().map(|a| Item::Album(album_item(a))));
        }
        if let Ok(a) = artistas {
            itens.extend(a.items.iter().map(|a| Item::Artista(artista_item(a))));
        }
        CorpoDaResposta::itens(itens)
    }

    /// Um erro num pedido com a conta: se o YouTube recusou o cookie, a conta sai e a tela pede para colar de novo.
    fn erro_com_a_conta(&mut self, e: &Error) -> CorpoDaResposta {
        let recusada = matches!(e, Error::Auth(_)) || matches!(e, Error::HttpStatus(401 | 403, _));
        if self.dentro && recusada {
            self.dentro = false;
            self.erro_da_conta = Some("o YouTube não aceitou mais os cookies; copie e cole de novo".into());
            let _ = self.esperar(self.rp.user_auth_remove_cookie());
            return CorpoDaResposta::erro_com(
                Causa::SessaoRecusada,
                "A conta do YouTube Music saiu: cole os cookies de novo.",
            );
        }
        erro_do_youtube(e)
    }

    /// Entra com o que a pessoa colou (o cabeçalho Cookie ou um cookies.txt). O `rustypipe` confere no YouTube.
    fn entrar(&mut self, chave: Option<&str>) -> CorpoDaResposta {
        let Some(colado) = chave.and_then(conta::ler_colado) else {
            let motivo = "o que foi colado não é o cabeçalho Cookie de uma conta do Google";
            self.erro_da_conta = Some(motivo.into());
            return CorpoDaResposta::erro(format!("Não deu para entrar: {motivo}."));
        };
        let feito = match colado {
            conta::Colado::Cabecalho(c) => self.esperar(self.rp.user_auth_set_cookie(c)),
            conta::Colado::CookiesTxt(t) => self.esperar(self.rp.user_auth_set_cookie_txt(&t)),
        };
        match feito {
            Ok(()) => {
                self.dentro = true;
                self.erro_da_conta = None;
                CorpoDaResposta::Ok
            }
            Err(e) => {
                let motivo = format!("o YouTube não aceitou os cookies ({e})");
                self.erro_da_conta = Some(motivo.clone());
                CorpoDaResposta::erro(format!("Não deu para entrar: {motivo}."))
            }
        }
    }

    fn sair(&mut self) -> CorpoDaResposta {
        let _ = self.esperar(self.rp.user_auth_remove_cookie());
        self.dentro = false;
        self.erro_da_conta = None;
        CorpoDaResposta::Ok
    }

    fn artista(&self, id: &str) -> CorpoDaResposta {
        match self.esperar(self.rp.query().music_artist(id, false)) {
            Ok(a) => {
                let mut itens: Vec<Item> = a.tracks.iter().map(|t| Item::Faixa(faixa(t))).collect();
                itens.extend(a.albums.iter().map(|al| Item::Album(album_item(al))));
                com_detalhe(itens, conversao::detalhe_do_artista(&a))
            }
            Err(e) => erro_do_youtube(&e),
        }
    }

    /// O rádio de uma faixa ou de um artista (o artista diz qual é o rádio dele), sem a semente.
    /// A letra (o texto do YouTube Music) ou, com `legendas`, as legendas escritas por gente do vídeo, no `idioma`
    /// pedido ou nas primeiras. "Não tem" é `ok`.
    fn letra(&self, id: &str, legendas: bool, idioma: Option<&str>) -> CorpoDaResposta {
        if !legendas {
            let detalhes = match self.esperar(self.rp.query().music_details(id)) {
                Ok(d) => d,
                Err(e) => return erro_do_youtube(&e),
            };
            let Some(lyrics_id) = detalhes.lyrics_id else { return CorpoDaResposta::Ok };
            return match self.esperar(self.rp.query().music_lyrics(&lyrics_id)) {
                Ok(l) if !l.body.trim().is_empty() => CorpoDaResposta::Letra {
                    formato: provedores::FormatoDaLetra::Texto,
                    conteudo: l.body,
                    idioma: None,
                    legendas: Vec::new(),
                },
                Ok(_) => CorpoDaResposta::Ok,
                Err(e) => erro_do_youtube(&e),
            };
        }
        let player = match self.esperar(self.rp.query().player(id)) {
            Ok(p) => p,
            Err(e) => return erro_do_youtube(&e),
        };
        // As automáticas (do reconhecimento de fala) ficam de fora: erram demais para servir de letra.
        let escritas: Vec<_> = player.subtitles.iter().filter(|s| !s.auto_generated).collect();
        let escolhida =
            idioma.and_then(|i| escritas.iter().find(|s| s.lang == i)).or_else(|| escritas.first()).copied();
        let Some(legenda) = escolhida else { return CorpoDaResposta::Ok };
        let endereco = format!("{}&fmt=json3", legenda.url);
        let lido = self.esperar(async { self.http.get(&endereco).send().await?.json::<serde_json::Value>().await });
        match lido.ok().as_ref().and_then(conversao::lrc_das_legendas) {
            Some(lrc) => CorpoDaResposta::Letra {
                formato: provedores::FormatoDaLetra::Lrc,
                conteudo: lrc,
                idioma: Some(legenda.lang.clone()),
                legendas: escritas
                    .iter()
                    .map(|s| provedores::Legenda { idioma: s.lang.clone(), nome: s.lang_name.clone() })
                    .collect(),
            },
            None => CorpoDaResposta::Ok,
        }
    }

    fn radio(&self, semente: Option<&str>, artista: Option<&str>) -> CorpoDaResposta {
        let q = self.rp.query();
        let resultado = match (semente, artista) {
            (Some(f), _) => self.esperar(q.music_radio_track(f)),
            (None, Some(a)) => match self.esperar(q.music_artist(a, false)) {
                Ok(artista) => match artista.radio_id {
                    Some(r) => self.esperar(q.music_radio(r)),
                    None => return CorpoDaResposta::erro("este artista não tem rádio no YouTube Music"),
                },
                Err(e) => Err(e),
            },
            (None, None) => return CorpoDaResposta::erro("o rádio precisa de uma faixa ou de um artista"),
        };
        match resultado {
            Ok(p) => CorpoDaResposta::itens(
                p.items.iter().filter(|t| Some(t.id.as_str()) != semente).map(|t| Item::Faixa(faixa(t))).collect(),
            ),
            Err(e) => erro_do_youtube(&e),
        }
    }

    /// O endereço do áudio, pela rota direta. Uma faixa sem endereço direto (com DRM, por exemplo) não toca.
    fn resolver(&mut self, id: &str) -> CorpoDaResposta {
        let audio = self.rt.block_on(async {
            let demorou = |_| visionos::Falha::nova(Causa::Rede, "o YouTube demorou demais");
            tokio::time::timeout(PRAZO_DO_AUDIO, self.direto.audio(id)).await.map_err(demorou).and_then(|r| r)
        });
        match audio {
            // O googlevideo serve os endereços desse cliente para o agente dele.
            Ok(a) => CorpoDaResposta::Fonte(Fonte::Endereco {
                url: a.url,
                cabecalhos: vec![("User-Agent".into(), visionos::AGENTE.into())],
                formato: Some("m4a".into()),
                duracao_s: a.duracao_s,
                partes: Vec::new(),
                ao_vivo: false,
            }),
            Err(f) => CorpoDaResposta::Erro {
                mensagem: format!("o YouTube Music não deu o áudio desta faixa: {}", f.motivo),
                causa: f.causa,
            },
        }
    }
}

impl Servico for YoutubeMusic {
    fn apresentacao(&self) -> Apresentacao {
        Apresentacao {
            nome: "YouTube Music".into(),
            servico: "youtube-music".into(),
            versao: env!("CARGO_PKG_VERSION").into(),
            protocolo: VERSAO_DO_PROTOCOLO,
            capacidades: vec![
                Capacidade::Busca,
                Capacidade::Inicio,
                Capacidade::Album,
                Capacidade::Artista,
                Capacidade::Playlists,
                Capacidade::Radio,
                Capacidade::Letra,
                Capacidade::Audio,
                Capacidade::Conta,
                Capacidade::Biblioteca,
            ],
            identidade: Some(Identidade {
                cor: Some(conversao::COR.into()),
                logo: Some(include_str!("logo.svg").into()),
            }),
            conta: Some(conta::conta(self.dentro, self.erro_da_conta.clone())),
        }
    }

    fn atender(&mut self, pedido: CorpoDoPedido) -> CorpoDaResposta {
        match pedido {
            CorpoDoPedido::Buscar { texto, limite } => self.buscar(&texto, limite),
            CorpoDoPedido::Inicio => self.inicio(),
            CorpoDoPedido::Album { album } => self.album(&album),
            CorpoDoPedido::Playlist { playlist } => self.playlist(&playlist),
            CorpoDoPedido::Artista { artista } => self.artista(&artista),
            CorpoDoPedido::Resolver { faixa } => self.resolver(&faixa),
            CorpoDoPedido::Radio { faixa, artista } => self.radio(faixa.as_deref(), artista.as_deref()),
            CorpoDoPedido::Letra { faixa, legendas, idioma } => self.letra(&faixa, legendas, idioma.as_deref()),
            CorpoDoPedido::Biblioteca => self.biblioteca(),
            CorpoDoPedido::Entrar { chave } => self.entrar(chave.as_ref().map(|c| c.0.as_str())),
            CorpoDoPedido::Sair => self.sair(),
            CorpoDoPedido::Conta => CorpoDaResposta::Conta(conta::conta(self.dentro, self.erro_da_conta.clone())),
            outro => erro(format!("o provedor do YouTube Music não sabe responder {outro:?}")),
        }
    }
}

/// O modo de teste: busca, mostra os resultados e resolve a primeira faixa.
fn testar(yt: &mut YoutubeMusic, texto: &str) {
    let CorpoDaResposta::Itens { itens, .. } = yt.buscar(texto, 5) else {
        eprintln!("a busca falhou: {:?}", yt.buscar(texto, 5));
        return;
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
    let faixas: Vec<_> = itens.iter().filter_map(Item::faixa).collect();
    let com_album = faixas.iter().filter(|f| f.album_id.is_some()).count();
    let com_artista = faixas.iter().filter(|f| f.id_do_artista(0).is_some()).count();
    println!("ids: {com_album} de {} com álbum, {com_artista} com artista", faixas.len());
    // A primeira faixa (o melhor resultado, o primeiro item, pode ser um artista ou um álbum).
    let Some(primeira) = itens.iter().find_map(Item::faixa) else { return };
    match yt.resolver(&primeira.id) {
        CorpoDaResposta::Fonte(Fonte::Endereco { url, duracao_s, cabecalhos, .. }) => {
            for (nome, valor) in &cabecalhos {
                println!("cabeçalho {nome}: {valor}");
            }
            println!("endereço da primeira ({duracao_s:?} s):\n{url}");
        }
        outra => println!("não resolveu: {outra:?}"),
    }
}

fn main() {
    let mut yt = match YoutubeMusic::novo() {
        Ok(y) => y,
        Err(e) => {
            eprintln!("o provedor do YouTube Music não abriu: {e}");
            std::process::exit(1);
        }
    };
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--teste") {
        testar(&mut yt, args.get(i + 1).map_or("daft punk", String::as_str));
        return;
    }
    if let Err(e) = servir(std::io::stdin().lock(), std::io::stdout(), &mut yt) {
        eprintln!("youtube-music: {e}");
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use rustypipe::error::ExtractionError;

    #[test]
    fn a_causa_dos_erros_do_youtube() {
        assert_eq!(causa_de(&Error::Http("sem conexão".into())), Some(Causa::Rede));
        assert_eq!(causa_de(&Error::HttpStatus(429, "".into())), Some(Causa::Limite));
        assert_eq!(causa_de(&Error::HttpStatus(502, "".into())), Some(Causa::Rede));
        let sumiu = ExtractionError::NotFound { id: "x".into(), msg: "".into() };
        assert_eq!(causa_de(&Error::Extraction(sumiu)), Some(Causa::Indisponivel));
        assert_eq!(causa_de(&Error::Other("?".into())), None);
    }
}
