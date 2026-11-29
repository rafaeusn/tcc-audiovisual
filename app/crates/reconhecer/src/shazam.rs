//! O pedido ao Shazam e a leitura da resposta.
//!
//! O endereço, o corpo e os campos lidos seguem o SongRec (<https://github.com/marin-m/SongRec>,
//! `src/core/fingerprinting/communication.rs` e `src/core/http_task.rs`), GPL-3.0-or-later, de marin-m. Só a
//! impressão digital vai para o Shazam, nunca o som.

use crate::assinatura::Assinatura;
use crate::formato;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// O que o Shazam diz de uma música.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reconhecida {
    pub titulo: String,
    pub artista: String,
    pub album: Option<String>,
    pub ano: Option<String>,
    pub isrc: Option<String>,
    /// O endereço da capa.
    pub capa: Option<String>,
    /// Onde, na música, começa o trecho que foi reconhecido (segundos).
    pub inicio_s: Option<f64>,
    /// A chave da música no Shazam.
    pub chave: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Falha {
    /// O Shazam pediu para esperar (muitos pedidos deste IP).
    Limite,
    Rede(String),
    Resposta(String),
}

impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Limite => write!(f, "o Shazam pediu um tempo (muitos pedidos)"),
            Self::Rede(e) => write!(f, "sem conexão com o Shazam: {e}"),
            Self::Resposta(e) => write!(f, "resposta estranha do Shazam: {e}"),
        }
    }
}

/// Agentes de aparelhos Android, como o SongRec manda (o Shazam espera o app do celular).
const AGENTES: [&str; 4] = [
    "Dalvik/2.1.0 (Linux; U; Android 5.0.2; VS980 4G Build/LRX22G)",
    "Dalvik/2.1.0 (Linux; U; Android 6.0.1; SM-G920F Build/MMB29K)",
    "Dalvik/2.1.0 (Linux; U; Android 5.1.1; SM-J700H Build/LMY48B)",
    "Dalvik/2.1.0 (Linux; U; Android 5.0; SM-G900F Build/LRX21T)",
];

/// O corpo do pedido (como o do SongRec, com a mesma posição fixa).
pub fn corpo(a: &Assinatura, agora_ms: u64) -> Option<String> {
    let amostras_ms = (a.amostras as f32 / a.taxa_hz as f32 * 1000.0) as u32;
    Some(
        json!({
            "geolocation": { "altitude": 300, "latitude": 45, "longitude": 2 },
            "signature": { "samplems": amostras_ms, "timestamp": agora_ms, "uri": formato::em_uri(a)? },
            "timestamp": agora_ms,
            "timezone": "Europe/Paris"
        })
        .to_string(),
    )
}

/// Um identificador com cara de UUID (o Shazam só quer um diferente a cada pedido).
fn uuid(semente: u64) -> String {
    let mut x = semente ^ 0x9e37_79b9_7f4a_7c15;
    let mut parte = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let (a, b) = (parte(), parte());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        0x8000 | (b >> 48) & 0x3fff,
        b & 0xffff_ffff_ffff
    )
}

/// Lê a resposta: `Ok(None)` quando o Shazam não achou a música.
pub fn ler_resposta(v: &Value) -> Result<Option<Reconhecida>, Falha> {
    if !v.is_object() {
        return Err(Falha::Resposta("não é um objeto".into()));
    }
    let faixa = &v["track"];
    let (Some(titulo), Some(artista)) = (faixa["title"].as_str(), faixa["subtitle"].as_str()) else {
        return Ok(None);
    };
    let mut album = None;
    let mut ano = None;
    if let Some(secoes) = faixa["sections"].as_array()
        && let Some(cancao) = secoes.iter().find(|s| s["type"] == "SONG")
    {
        for m in cancao["metadata"].as_array().into_iter().flatten() {
            match (m["title"].as_str(), m["text"].as_str()) {
                (Some("Album"), Some(t)) => album = Some(t.to_string()),
                (Some("Released"), Some(t)) => ano = Some(t.to_string()),
                _ => {}
            }
        }
    }
    let texto = |c: &Value| c.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    Ok(Some(Reconhecida {
        titulo: titulo.to_string(),
        artista: artista.to_string(),
        album,
        ano,
        isrc: texto(&faixa["isrc"]),
        capa: texto(&faixa["images"]["coverarthq"]).or_else(|| texto(&faixa["images"]["coverart"])),
        inicio_s: v["matches"][0]["offset"].as_f64().filter(|o| o.is_finite() && *o >= 0.0),
        chave: texto(&faixa["key"]),
    }))
}

/// Pergunta ao Shazam que música é esta impressão digital.
pub fn perguntar(a: &Assinatura) -> Result<Option<Reconhecida>, Falha> {
    static PEDIDOS: AtomicU64 = AtomicU64::new(0);
    let agora = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let agora_ms = agora.as_millis() as u64;
    let n = PEDIDOS.fetch_add(1, Ordering::Relaxed);
    let corpo = corpo(a, agora_ms).ok_or_else(|| Falha::Resposta("taxa do som desconhecida".into()))?;
    let semente = agora.as_nanos() as u64 ^ u64::from(std::process::id()) << 32 ^ n;
    let url = format!(
        "https://amp.shazam.com/discovery/v5/en/US/android/-/tag/{}/{}?sync=true&webv3=true&sampling=true&connected=\
         &shazamapiversion=v3&sharehub=true&video=v3",
        uuid(semente).to_uppercase(),
        uuid(semente.rotate_left(17))
    );
    let mut construtor = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .user_agent(AGENTES[(semente % AGENTES.len() as u64) as usize]);
    match native_tls::TlsConnector::new() {
        Ok(tls) => construtor = construtor.tls_connector(std::sync::Arc::new(tls)),
        Err(e) => return Err(Falha::Rede(format!("sem TLS: {e}"))),
    }
    let resposta = construtor
        .build()
        .post(&url)
        .set("Content-Language", "en_US")
        .set("Content-Type", "application/json")
        .send_string(&corpo);
    let texto = match resposta {
        Ok(r) => r.into_string().map_err(|e| Falha::Rede(e.to_string()))?,
        Err(ureq::Error::Status(429, _)) => return Err(Falha::Limite),
        Err(ureq::Error::Status(codigo, _)) => return Err(Falha::Resposta(format!("HTTP {codigo}"))),
        Err(e) => return Err(Falha::Rede(e.to_string())),
    };
    let v: Value = serde_json::from_str(&texto).map_err(|e| Falha::Resposta(e.to_string()))?;
    ler_resposta(&v)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    #[test]
    fn o_corpo_leva_a_impressao_e_o_tempo_inteiro() {
        let a = Assinatura { taxa_hz: 16000, amostras: 3 * 16000, faixas: Default::default() };
        let v: Value = serde_json::from_str(&corpo(&a, 1_731_400_000_000).expect("taxa conhecida")).expect("json");
        assert_eq!(v["timestamp"], 1_731_400_000_000_u64);
        assert_eq!(v["signature"]["samplems"], 3000);
        assert!(v["signature"]["uri"].as_str().is_some_and(|u| u.starts_with("data:audio/vnd.shazam.sig;base64,")));
    }

    #[test]
    fn le_a_musica_reconhecida() {
        let v: Value = serde_json::from_str(
            r#"{"matches":[{"id":"1","offset":64.32,"timeskew":0.0}],
                "track":{"key":"5933917","title":"Blinding Lights","subtitle":"The Weeknd","isrc":"USUG11904206",
                  "images":{"coverart":"https://capa/400.jpg","coverarthq":"https://capa/hq.jpg"},
                  "sections":[{"type":"SONG","metadata":[{"title":"Album","text":"After Hours"},
                                                         {"title":"Released","text":"2019"}]},
                              {"type":"LYRICS"}]}}"#,
        )
        .expect("json");
        let r = ler_resposta(&v).expect("resposta boa").expect("achou");
        assert_eq!((r.titulo.as_str(), r.artista.as_str()), ("Blinding Lights", "The Weeknd"));
        assert_eq!(
            (r.album.as_deref(), r.ano.as_deref(), r.isrc.as_deref()),
            (Some("After Hours"), Some("2019"), Some("USUG11904206"))
        );
        assert_eq!(
            (r.capa.as_deref(), r.inicio_s, r.chave.as_deref()),
            (Some("https://capa/hq.jpg"), Some(64.32), Some("5933917"))
        );
    }

    #[test]
    fn sem_musica_e_nenhuma_e_lixo_e_erro() {
        let v: Value = serde_json::from_str(r#"{"matches":[],"retryms":12000,"timestamp":1}"#).expect("json");
        assert_eq!(ler_resposta(&v), Ok(None));
        assert!(ler_resposta(&Value::Null).is_err());
    }

    #[test]
    fn os_identificadores_mudam_e_parecem_uuid() {
        let (a, b) = (uuid(1), uuid(2));
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(a.matches('-').count(), 4);
        assert_eq!(&a[14..15], "4");
    }
}
