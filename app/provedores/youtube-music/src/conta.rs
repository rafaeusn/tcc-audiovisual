//! A conta do YouTube Music (fase 3, parte 6): entra-se colando o cabeçalho Cookie copiado do navegador (como o MixMusic
//! oferece e o `rustypipe` aceita; o login pelo código de aparelho não serve para a biblioteca do YouTube Music). O cache
//! do `rustypipe`, onde o cookie fica, é guardado cifrado para o usuário do Windows (DPAPI), e não em texto puro.

use provedores::{Conta, SituacaoDaConta};
use rustypipe::cache::CacheStorage;
use std::path::PathBuf;

/// O arquivo do cache cifrado, na pasta do provedor.
pub const ARQUIVO: &str = "rustypipe.dpapi";
/// O cache de antes, em texto puro (o `FileStorage` do `rustypipe`): lido uma vez e apagado.
const ANTIGO: &str = "rustypipe_cache.json";

/// O cache do `rustypipe` cifrado pela DPAPI.
pub struct CacheCifrado {
    caminho: PathBuf,
}

impl CacheCifrado {
    /// Na pasta do provedor; o cache antigo, se há, passa para o cifrado e sai.
    pub fn na_pasta(pasta: &std::path::Path) -> Self {
        let caminho = pasta.join(ARQUIVO);
        let antigo = pasta.join(ANTIGO);
        if !caminho.exists()
            && let Ok(texto) = std::fs::read_to_string(&antigo)
            && servicos::cofre::guardar(&caminho, &texto).is_ok()
        {
            let _ = std::fs::remove_file(&antigo);
        }
        Self { caminho }
    }

    /// Há um cookie guardado (sem perguntar ao YouTube: ele é conferido no primeiro pedido com a conta).
    pub fn tem_cookie(&self) -> bool {
        self.read().is_some_and(|t| tem_cookie(&t))
    }
}

impl CacheStorage for CacheCifrado {
    fn write(&self, data: &str) {
        if let Err(e) = servicos::cofre::guardar(&self.caminho, data) {
            eprintln!("youtube-music: o cache não foi guardado ({e})");
        }
    }

    fn read(&self) -> Option<String> {
        servicos::cofre::ler(&self.caminho)
    }
}

/// O cache do `rustypipe` tem um cookie (`auth_cookie` preenchido).
pub fn tem_cookie(cache: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(cache)
        .ok()
        .and_then(|v| v.get("auth_cookie").cloned())
        .is_some_and(|c| !c.is_null())
}

/// O que a pessoa colou, como o `rustypipe` quer: um `cookies.txt` (o formato do Netscape, que as extensões exportam)
/// ou o valor do cabeçalho, com ou sem o `Cookie:` na frente.
#[derive(Debug, PartialEq, Eq)]
pub enum Colado {
    CookiesTxt(String),
    Cabecalho(String),
}

pub fn ler_colado(texto: &str) -> Option<Colado> {
    let texto = texto.trim();
    if texto.is_empty() {
        return None;
    }
    // O cookies.txt tem uma linha por cookie, com os campos separados por tabulação.
    if texto.lines().any(|l| l.split('\t').count() >= 7) {
        return Some(Colado::CookiesTxt(texto.to_string()));
    }
    let valor = match texto.split_once(':') {
        Some((nome, resto)) if nome.trim().eq_ignore_ascii_case("cookie") => resto.trim(),
        _ => texto,
    };
    // Um cabeçalho de verdade tem pares nome=valor; o da conta do Google, o SAPISID (ou um dos parecidos).
    (valor.contains('=') && valor.contains("SAPISID")).then(|| Colado::Cabecalho(valor.to_string()))
}

/// A conta para a tela: opcional (o YouTube Music funciona sem ela) e de colar.
pub fn conta(dentro: bool, erro: Option<String>) -> Conta {
    Conta {
        situacao: if dentro { SituacaoDaConta::Dentro } else { SituacaoDaConta::Fora },
        nome: dentro.then(|| "sua conta do Google".to_string()),
        erro,
        colar: true,
        opcional: true,
        ..Conta::default()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_o_que_a_pessoa_colou() {
        let cabecalho = "Cookie: VISITOR_INFO1_LIVE=x; SAPISID=abc/def; __Secure-3PAPISID=abc";
        assert_eq!(
            ler_colado(cabecalho),
            Some(Colado::Cabecalho("VISITOR_INFO1_LIVE=x; SAPISID=abc/def; __Secure-3PAPISID=abc".into()))
        );
        assert_eq!(ler_colado("SAPISID=abc; SID=x"), Some(Colado::Cabecalho("SAPISID=abc; SID=x".into())));
        let txt = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t1999999999\tSAPISID\tabc\n";
        assert!(matches!(ler_colado(txt), Some(Colado::CookiesTxt(_))));
        assert_eq!(ler_colado("   "), None);
        assert_eq!(ler_colado("um texto qualquer que não é cookie"), None, "sem a conta do Google, nem tenta");
    }

    #[test]
    fn sabe_se_o_cache_tem_cookie() {
        assert!(tem_cookie(r#"{"clients":{},"auth_cookie":{"cookie":"SAPISID=x"}}"#));
        assert!(!tem_cookie(r#"{"clients":{},"auth_cookie":null}"#));
        assert!(!tem_cookie(r#"{"clients":{}}"#));
        assert!(!tem_cookie("lixo"));
        let c = conta(false, Some("os cookies venceram".into()));
        assert!(c.colar && c.opcional && c.situacao == SituacaoDaConta::Fora);
        assert_eq!(conta(true, None).situacao, SituacaoDaConta::Dentro);
    }
}
