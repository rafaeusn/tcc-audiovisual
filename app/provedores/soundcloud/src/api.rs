//! Os pedidos à API v2 do SoundCloud, com o `client_id` público do site (como o yt-dlp faz): tirado dos scripts da
//! página inicial, guardado na pasta de dados do provedor e relido quando o SoundCloud o recusa.

use crate::conversao::{client_id_no_texto, scripts_da_pagina};
use provedores::Causa;
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const API: &str = "https://api-v2.soundcloud.com";
const SITE: &str = "https://soundcloud.com/";
/// O site só entrega os scripts a um navegador.
const AGENTE: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";
/// O maior texto lido de uma resposta (uma lista HLS, um JSON de página, um script do site).
const MAXIMO: u64 = 16 * 1024 * 1024;

/// Por que um pedido não deu.
#[derive(Clone, Debug, PartialEq)]
pub enum Falha {
    Rede(String),
    Status(u16),
    Resposta(String),
}

impl Falha {
    pub fn causa(&self) -> Option<Causa> {
        match self {
            Self::Rede(_) => Some(Causa::Rede),
            Self::Status(429) => Some(Causa::Limite),
            Self::Status(404 | 410) => Some(Causa::Indisponivel),
            Self::Status(500..=599) => Some(Causa::Rede),
            Self::Status(_) | Self::Resposta(_) => Some(Causa::Quebrado),
        }
    }
}

impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rede(e) => write!(f, "sem conexão com o SoundCloud ({e})"),
            Self::Status(429) => f.write_str("o SoundCloud pediu um tempo (pedidos demais)"),
            Self::Status(404 | 410) => f.write_str("o SoundCloud não tem mais isto"),
            Self::Status(c) => write!(f, "o SoundCloud respondeu {c}"),
            Self::Resposta(e) => write!(f, "o SoundCloud respondeu algo que não deu para ler ({e})"),
        }
    }
}

#[derive(Clone)]
pub struct Api {
    agente: ureq::Agent,
    pasta: Option<PathBuf>,
    client_id: Arc<Mutex<Option<String>>>,
}

fn do_erro(e: ureq::Error) -> Falha {
    match e {
        ureq::Error::Status(c, _) => Falha::Status(c),
        outro => Falha::Rede(outro.to_string()),
    }
}

fn ler_texto(r: ureq::Response) -> Result<String, Falha> {
    let mut s = String::new();
    r.into_reader().take(MAXIMO).read_to_string(&mut s).map_err(|e| Falha::Rede(e.to_string()))?;
    Ok(s)
}

impl Api {
    pub fn novo() -> Result<Self, String> {
        let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
        let agente = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(12))
            .user_agent(AGENTE)
            .tls_connector(Arc::new(tls))
            .build();
        let pasta = std::env::var_os("TCCPLAYER_PROVEDOR_DADOS").map(PathBuf::from);
        if let Some(p) = &pasta {
            let _ = std::fs::create_dir_all(p);
        }
        let guardado = pasta
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p.join("client_id.txt")).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| s.len() == 32);
        Ok(Self { agente, pasta, client_id: Arc::new(Mutex::new(guardado)) })
    }

    /// O `client_id`: o guardado ou, com `renovar` (ou sem nenhum), o que os scripts do site têm agora.
    fn client_id(&self, renovar: bool) -> Result<String, Falha> {
        let mut atual = self.client_id.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !renovar && let Some(id) = atual.as_ref() {
            return Ok(id.clone());
        }
        let html = ler_texto(self.agente.get(SITE).call().map_err(do_erro)?)?;
        // O último script costuma ser o que tem o client_id: procura de trás para a frente.
        for script in scripts_da_pagina(&html).iter().rev() {
            let Ok(r) = self.agente.get(script).call() else { continue };
            if let Some(id) = ler_texto(r).ok().as_deref().and_then(client_id_no_texto) {
                if let Some(p) = &self.pasta {
                    let _ = std::fs::write(p.join("client_id.txt"), &id);
                }
                *atual = Some(id.clone());
                return Ok(id);
            }
        }
        Err(Falha::Resposta("o client_id não está mais nos scripts do site".into()))
    }

    /// Um GET com o `client_id`; recusado (401 ou 403), relê o `client_id` e tenta uma vez mais.
    fn com_client_id(&self, url: &str, consulta: &[(&str, &str)]) -> Result<ureq::Response, Falha> {
        for renovar in [false, true] {
            let id = self.client_id(renovar)?;
            let mut pedido = self.agente.get(url).query("client_id", &id);
            for (k, v) in consulta {
                pedido = pedido.query(k, v);
            }
            match pedido.call() {
                Ok(r) => return Ok(r),
                Err(ureq::Error::Status(401 | 403, _)) if !renovar => {}
                Err(e) => return Err(do_erro(e)),
            }
        }
        Err(Falha::Status(401))
    }

    /// Um JSON da API (`caminho` começa com `/`).
    pub fn json(&self, caminho: &str, consulta: &[(&str, &str)]) -> Result<Value, Falha> {
        self.json_de(&format!("{API}{caminho}"), consulta)
    }

    /// Um JSON de um endereço da API inteiro (o de uma transcoding).
    pub fn json_de(&self, url: &str, consulta: &[(&str, &str)]) -> Result<Value, Falha> {
        let texto = ler_texto(self.com_client_id(url, consulta)?)?;
        serde_json::from_str(&texto).map_err(|e| Falha::Resposta(e.to_string()))
    }

    /// Um texto qualquer (a lista HLS).
    pub fn texto(&self, url: &str) -> Result<String, Falha> {
        ler_texto(self.agente.get(url).call().map_err(do_erro)?)
    }

    /// Quantos bytes um endereço tem: pelo `HEAD` ou, se o servidor não diz, pedindo um byte e lendo o total.
    pub fn tamanho(&self, url: &str) -> Result<u64, Falha> {
        if let Ok(r) = self.agente.head(url).call()
            && let Some(n) = r.header("Content-Length").and_then(|v| v.trim().parse().ok())
        {
            return Ok(n);
        }
        let r = self.agente.get(url).set("Range", "bytes=0-0").call().map_err(do_erro)?;
        r.header("Content-Range")
            .and_then(|v| v.rsplit('/').next())
            .and_then(|t| t.trim().parse().ok())
            .ok_or_else(|| Falha::Resposta("o tamanho de um pedaço não veio".into()))
    }
}
