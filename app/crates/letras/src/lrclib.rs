//! Busca no LRCLIB (<https://lrclib.net/docs>): aberto, sem conta e sem chave.
//!
//! Primeiro a pergunta exata (`/api/get`, com a duração); se não houver, a busca (`/api/search`) e a escolha pela
//! duração mais próxima. A duração é o que evita a letra de outra versão da mesma música, que sairia de sincronia.

use crate::texto::normalizar;
use nucleo::{Erro, Resultado};
use serde::Deserialize;
use std::io::Read;
use std::time::Duration;

const RAIZ: &str = "https://lrclib.net/api";
/// O LRCLIB pede que cada app se identifique. O nome é genérico: não diz quem é a pessoa nem o computador.
const AGENTE: &str = concat!("Player-Escuta/", env!("CARGO_PKG_VERSION"));
/// Resposta maior que isto não é uma letra: para de ler.
pub(crate) const MAXIMO_DA_RESPOSTA: u64 = 2 * 1024 * 1024;
/// Diferença de duração aceita entre a faixa e a letra, em segundos.
const FOLGA_EXATA_S: f64 = 2.0;
const FOLGA_MAXIMA_S: f64 = 5.0;

/// O que se sabe da faixa. Título e artista já passados por [`crate::limpar`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pedido {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub duracao_s: Option<f64>,
    /// O id do vídeo, quando a faixa é do YouTube Music (a Unison acha a letra por ele).
    pub video_id: Option<String>,
    /// O id da faixa no Spotify (base62), quando a faixa é de lá (a AMLL acha a letra por ele).
    pub spotify_id: Option<String>,
}

/// Uma letra como o LRCLIB devolve.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Registro {
    pub track_name: String,
    pub artist_name: String,
    pub album_name: String,
    pub duration: f64,
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    /// Texto no formato LRC.
    pub synced_lyrics: Option<String>,
}

impl Registro {
    /// A letra tem os tempos de cada linha.
    pub fn sincronizada(&self) -> bool {
        self.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty())
    }

    fn tem_algo(&self) -> bool {
        self.instrumental || self.sincronizada() || self.plain_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty())
    }
}

/// Os dois nomes são o mesmo, ou um está dentro do outro ("Banda" e "Banda e Convidado").
fn combina(a: &str, b: &str) -> bool {
    let (a, b) = (normalizar(a), normalizar(b));
    !a.is_empty() && !b.is_empty() && (a == b || a.contains(&b) || b.contains(&a))
}

/// Escolhe, entre os resultados de uma busca, a letra da faixa pedida.
///
/// Só entra quem tem o mesmo título (e o mesmo artista, quando se sabe qual é). Com a duração conhecida, a letra
/// precisa estar a até 5 s dela; uma sincronizada a até 2 s ganha de qualquer outra. Sem a duração, vale a primeira
/// sincronizada (a busca já vem ordenada por relevância).
pub fn escolher(candidatos: Vec<Registro>, pedido: &Pedido) -> Option<Registro> {
    let duracao = pedido.duracao_s.filter(|d| d.is_finite() && *d > 0.0);
    let mut melhor: Option<(f64, Registro)> = None;
    for c in candidatos {
        if !c.tem_algo() || !combina(&c.track_name, &pedido.titulo) {
            continue;
        }
        if !pedido.artista.is_empty() && !combina(&c.artist_name, &pedido.artista) {
            continue;
        }
        let distancia = duracao.map_or(0.0, |d| (c.duration - d).abs());
        if distancia > FOLGA_MAXIMA_S {
            continue;
        }
        // Nota menor é melhor: sincronizada e perto primeiro; depois sincronizada; por fim só texto.
        let nota = distancia
            + if !c.sincronizada() {
                100.0
            } else if distancia <= FOLGA_EXATA_S {
                0.0
            } else {
                10.0
            };
        if melhor.as_ref().is_none_or(|(n, _)| nota < *n) {
            melhor = Some((nota, c));
        }
    }
    melhor.map(|(_, c)| c)
}

pub struct Cliente {
    pub(crate) agente: ureq::Agent,
    /// Para o Genius: o anti-robô dele responde 403 à conexão com o TLS do Windows (e 200 ao rustls).
    pub(crate) agente_rustls: ureq::Agent,
    /// As fontes que pediram um tempo (um 429) e até quando ficam de lado.
    pub(crate) descanso: std::sync::Mutex<std::collections::HashMap<crate::Fonte, std::time::Instant>>,
}

impl Cliente {
    pub fn novo() -> Resultado<Self> {
        let tls = native_tls::TlsConnector::new().map_err(|e| Erro::Rede(e.to_string()))?;
        let agente = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(6))
            .timeout(Duration::from_secs(12))
            .user_agent(AGENTE)
            .tls_connector(std::sync::Arc::new(tls))
            .build();
        let agente_rustls = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(6))
            .timeout(Duration::from_secs(12))
            .user_agent(AGENTE)
            .build();
        Ok(Self { agente, agente_rustls, descanso: Default::default() })
    }

    /// `Ok(None)`: o LRCLIB respondeu e não tem a letra. `Err`: não deu para perguntar (sem internet, por exemplo).
    pub fn buscar(&self, pedido: &Pedido) -> Resultado<Option<Registro>> {
        if pedido.titulo.trim().is_empty() {
            return Ok(None);
        }
        let duracao = pedido.duracao_s.filter(|d| d.is_finite() && *d > 0.0);

        // A pergunta exata precisa do artista.
        if !pedido.artista.is_empty() {
            let mut exata = self
                .agente
                .get(&format!("{RAIZ}/get"))
                .query("track_name", &pedido.titulo)
                .query("artist_name", &pedido.artista);
            if !pedido.album.is_empty() {
                exata = exata.query("album_name", &pedido.album);
            }
            if let Some(d) = duracao {
                exata = exata.query("duration", &format!("{}", d.round() as i64));
            }
            if let Some(corpo) = ler(exata.call())?
                && let Ok(registro) = serde_json::from_str::<Registro>(&corpo)
                && registro.tem_algo()
            {
                return Ok(Some(registro));
            }
        }

        let mut busca = self.agente.get(&format!("{RAIZ}/search")).query("track_name", &pedido.titulo);
        if !pedido.artista.is_empty() {
            busca = busca.query("artist_name", &pedido.artista);
        }
        let Some(corpo) = ler(busca.call())? else { return Ok(None) };
        let candidatos: Vec<Registro> =
            serde_json::from_str(&corpo).map_err(|e| Erro::Rede(format!("resposta inesperada do LRCLIB: {e}")))?;
        Ok(escolher(candidatos, pedido))
    }
}

impl Cliente {
    /// Busca livre, pelo texto que a pessoa digitou (nome da música, artista, um trecho). Devolve até 20
    /// resultados que tenham alguma letra, na ordem de relevância do LRCLIB.
    pub fn procurar(&self, consulta: &str) -> Resultado<Vec<Registro>> {
        let consulta = consulta.trim();
        if consulta.is_empty() {
            return Ok(Vec::new());
        }
        let Some(corpo) = ler(self.agente.get(&format!("{RAIZ}/search")).query("q", consulta).call())? else {
            return Ok(Vec::new());
        };
        let achados: Vec<Registro> =
            serde_json::from_str(&corpo).map_err(|e| Erro::Rede(format!("resposta inesperada do LRCLIB: {e}")))?;
        Ok(achados.into_iter().filter(Registro::tem_algo).take(20).collect())
    }
}

/// Uma letra para publicar no LRCLIB (`/api/publish`). Fica pública, para qualquer app.
#[derive(Clone, Debug, PartialEq)]
pub struct Publicacao {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub duracao_s: f64,
    /// O texto, sem os tempos.
    pub simples: String,
    /// O LRC por linha, quando a letra tem os tempos.
    pub sincronizada: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CorpoDaPublicacao<'a> {
    track_name: &'a str,
    artist_name: &'a str,
    album_name: &'a str,
    duration: i64,
    plain_lyrics: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    synced_lyrics: Option<&'a str>,
}

impl Publicacao {
    /// O JSON que o LRCLIB espera; a duração em segundos inteiros.
    pub fn corpo(&self) -> String {
        let corpo = CorpoDaPublicacao {
            track_name: &self.titulo,
            artist_name: &self.artista,
            album_name: &self.album,
            duration: self.duracao_s.round() as i64,
            plain_lyrics: &self.simples,
            synced_lyrics: self.sincronizada.as_deref(),
        };
        serde_json::to_string(&corpo).unwrap_or_default()
    }
}

/// Texto hexadecimal em bytes.
fn hex(texto: &str) -> Option<Vec<u8>> {
    if texto.is_empty() || !texto.len().is_multiple_of(2) || !texto.is_ascii() {
        return None;
    }
    (0..texto.len()).step_by(2).map(|i| u8::from_str_radix(&texto[i..i + 2], 16).ok()).collect()
}

/// O SHA-256 de `prefixo` + `nonce` não passa do alvo (comparados byte a byte, como o LRCLIB e o LRCGET fazem).
fn serve(prefixo: &str, nonce: u64, alvo: &[u8]) -> bool {
    use sha2::Digest;
    let resumo = sha2::Sha256::digest(format!("{prefixo}{nonce}").as_bytes());
    resumo.as_slice() <= alvo
}

/// Quantos números tentar antes de desistir (o LRCLIB pede uns 16 milhões em média; isto é bem mais).
const TENTATIVAS: u64 = 1 << 34;

/// A prova de trabalho do LRCLIB (como o LRCGET, MIT): o primeiro número cujo SHA-256 de `prefixo` + número não
/// passa do alvo. Demora (segundos), então roda numa thread. `None` com um alvo que não é um SHA-256 em hexadecimal.
pub fn resolver_desafio(prefixo: &str, alvo_hex: &str) -> Option<u64> {
    let alvo = hex(alvo_hex).filter(|a| a.len() == 32)?;
    (0..TENTATIVAS).find(|&n| serve(prefixo, n, &alvo))
}

#[derive(Deserialize)]
struct Desafio {
    prefix: String,
    target: String,
}

impl Cliente {
    /// Publica a letra no LRCLIB: pede o desafio, resolve e envia. Leva uns segundos; chame de uma thread.
    pub fn publicar(&self, p: &Publicacao) -> Resultado<()> {
        let corpo = ler_enviado(self.agente.post(&format!("{RAIZ}/request-challenge")).call())?;
        let desafio: Desafio =
            serde_json::from_str(&corpo).map_err(|e| Erro::Rede(format!("resposta inesperada do LRCLIB: {e}")))?;
        let nonce = resolver_desafio(&desafio.prefix, &desafio.target)
            .ok_or_else(|| Erro::Rede("o desafio do LRCLIB não deu para resolver".into()))?;
        let resposta = self
            .agente
            .post(&format!("{RAIZ}/publish"))
            .set("X-Publish-Token", &format!("{}:{nonce}", desafio.prefix))
            .set("Content-Type", "application/json")
            .send_string(&p.corpo());
        match resposta {
            Ok(r) if r.status() == 201 => Ok(()),
            Ok(r) => Err(Erro::Rede(format!("o LRCLIB respondeu {}", r.status()))),
            Err(e) => Err(erro_do_envio(e)),
        }
    }
}

/// O corpo de uma resposta de envio; qualquer código de erro vira erro, com o motivo que o LRCLIB der.
fn ler_enviado(resposta: Result<ureq::Response, ureq::Error>) -> Resultado<String> {
    let r = resposta.map_err(erro_do_envio)?;
    let mut corpo = String::new();
    r.into_reader().take(MAXIMO_DA_RESPOSTA).read_to_string(&mut corpo).map_err(|e| Erro::Rede(e.to_string()))?;
    Ok(corpo)
}

/// "o LRCLIB recusou (400): <motivo>", com o `message` do JSON de erro, quando houver.
fn erro_do_envio(e: ureq::Error) -> Erro {
    match e {
        ureq::Error::Status(codigo, r) => {
            let mut corpo = String::new();
            let _ = r.into_reader().take(64 * 1024).read_to_string(&mut corpo);
            let motivo = serde_json::from_str::<serde_json::Value>(&corpo)
                .ok()
                .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
                .filter(|m| !m.trim().is_empty());
            Erro::Rede(match motivo {
                Some(m) => format!("o LRCLIB recusou ({codigo}): {m}"),
                None => format!("o LRCLIB respondeu {codigo}"),
            })
        }
        e => Erro::Rede(e.to_string()),
    }
}

/// O corpo da resposta. `Ok(None)` para "não encontrado"; qualquer outra falha é erro de rede.
fn ler(resposta: Result<ureq::Response, ureq::Error>) -> Resultado<Option<String>> {
    match resposta {
        Ok(r) => {
            let mut corpo = String::new();
            r.into_reader()
                .take(MAXIMO_DA_RESPOSTA)
                .read_to_string(&mut corpo)
                .map_err(|e| Erro::Rede(e.to_string()))?;
            Ok(Some(corpo))
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(ureq::Error::Status(codigo, _)) => Err(Erro::Rede(format!("o LRCLIB respondeu {codigo}"))),
        Err(e) => Err(Erro::Rede(e.to_string())),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    fn registro(titulo: &str, artista: &str, duracao: f64, sincronizada: bool) -> Registro {
        Registro {
            track_name: titulo.into(),
            artist_name: artista.into(),
            album_name: String::new(),
            duration: duracao,
            instrumental: false,
            plain_lyrics: Some("linha de teste".into()),
            synced_lyrics: sincronizada.then(|| "[00:01.00]linha de teste".into()),
        }
    }

    fn pedido(duracao: Option<f64>) -> Pedido {
        Pedido {
            video_id: None,
            spotify_id: None,
            titulo: "Canção de Teste".into(),
            artista: "Banda Tal".into(),
            album: String::new(),
            duracao_s: duracao,
        }
    }

    #[test]
    fn resolve_um_desafio_facil() {
        // Alvo com o primeiro byte 0x0F: em média 1 em 16 serve.
        let alvo = format!("0F{}", "FF".repeat(31));
        let nonce = resolver_desafio("prefixo-de-teste", &alvo).expect("resolve");
        assert!(serve("prefixo-de-teste", nonce, &hex(&alvo).expect("hex")), "o achado vale");
        assert!((0..nonce).all(|n| !serve("prefixo-de-teste", n, &hex(&alvo).expect("hex"))), "é o primeiro");
    }

    #[test]
    fn alvo_invalido_nao_resolve() {
        assert_eq!(resolver_desafio("p", "zz"), None);
        assert_eq!(resolver_desafio("p", "0F0"), None, "tamanho ímpar");
        assert_eq!(resolver_desafio("p", ""), None);
    }

    #[test]
    fn publicacao_no_formato_do_lrclib() {
        let p = Publicacao {
            titulo: "Canção de Teste".into(),
            artista: "Banda Tal".into(),
            album: "Disco".into(),
            duracao_s: 201.6,
            simples: "linha de teste".into(),
            sincronizada: Some("[00:01.00]linha de teste\n".into()),
        };
        let json: serde_json::Value = serde_json::from_str(&p.corpo()).expect("json");
        assert_eq!(
            json,
            serde_json::json!({
                "trackName": "Canção de Teste",
                "artistName": "Banda Tal",
                "albumName": "Disco",
                "duration": 202,
                "plainLyrics": "linha de teste",
                "syncedLyrics": "[00:01.00]linha de teste\n",
            })
        );
        let so_texto = Publicacao { sincronizada: None, ..p };
        let json: serde_json::Value = serde_json::from_str(&so_texto.corpo()).expect("json");
        assert!(json.get("syncedLyrics").is_none(), "sem a sincronizada, o campo não vai");
    }

    #[test]
    fn le_a_resposta_do_lrclib() {
        let json = r#"{"id":1,"trackName":"Canção de Teste","artistName":"Banda Tal","albumName":"Disco",
                       "duration":201.0,"instrumental":false,"plainLyrics":"linha de teste",
                       "syncedLyrics":"[00:01.00]linha de teste","campoNovo":true}"#;
        let r: Registro = serde_json::from_str(json).expect("json");
        assert_eq!(r, Registro { album_name: "Disco".into(), ..registro("Canção de Teste", "Banda Tal", 201.0, true) });
        let vazio: Registro = serde_json::from_str(r#"{"trackName":"x","syncedLyrics":null}"#).expect("json");
        assert!(!vazio.tem_algo());
    }

    #[test]
    fn prefere_a_sincronizada_com_a_duracao_certa() {
        let candidatos = vec![
            registro("Canção de Teste", "Banda Tal", 200.0, false),
            registro("Canção de Teste", "Banda Tal", 204.0, true),
            registro("Canção de Teste", "Banda Tal", 201.0, true),
            registro("Canção de Teste (Ao Vivo)", "Banda Tal", 330.0, true),
        ];
        let escolhida = escolher(candidatos, &pedido(Some(200.0))).expect("acha");
        assert_eq!(escolhida.duration, 201.0);
    }

    #[test]
    fn duracao_distante_nao_serve() {
        let candidatos = vec![registro("Canção de Teste", "Banda Tal", 260.0, true)];
        assert_eq!(escolher(candidatos.clone(), &pedido(Some(200.0))), None);
        // Sem saber a duração, a primeira sincronizada vale.
        assert!(escolher(candidatos, &pedido(None)).is_some());
    }

    #[test]
    fn so_texto_vale_quando_nao_ha_sincronizada() {
        let candidatos = vec![
            registro("Canção de Teste", "Banda Tal", 203.0, false),
            registro("cancao de teste", "BANDA TAL", 200.0, false),
        ];
        assert_eq!(escolher(candidatos, &pedido(Some(200.0))).expect("acha").duration, 200.0);
    }

    #[test]
    fn outra_musica_ou_outro_artista_nao_entram() {
        let candidatos = vec![
            registro("Outra Coisa", "Banda Tal", 200.0, true),
            registro("Canção de Teste", "Gente Diferente", 200.0, true),
            Registro {
                track_name: "Canção de Teste".into(),
                artist_name: "Banda Tal".into(),
                duration: 200.0,
                ..Default::default()
            },
        ];
        assert_eq!(escolher(candidatos.clone(), &pedido(Some(200.0))), None);
        // Sem artista conhecido (título vindo do navegador), o título basta.
        let sem_artista = Pedido { artista: String::new(), ..pedido(Some(200.0)) };
        assert_eq!(escolher(candidatos, &sem_artista).expect("acha").artist_name, "Gente Diferente");
    }
}
