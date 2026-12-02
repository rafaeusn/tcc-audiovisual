//! Genius: o texto da letra (sem tempos) e os **significados** de cada trecho (as anotações da comunidade).
//!
//! - A busca e as anotações vêm da API do site (`genius.com/api/...`), que responde sem chave.
//! - A página da música responde 403 a programas (o anti-robô dela); o texto vem do `embed.js`, o mesmo que os sites usam
//!   para mostrar a letra embutida: um `document.write(JSON.parse('<html escapado>'))`.

use crate::fontes::{Achada, Fonte};
use crate::lrclib::{Cliente, Pedido};
use crate::texto::{normalizar, sem_entidades};
use nucleo::{Erro, Resultado};
use serde_json::Value;
use std::time::Duration;

const GENIUS: &str = "https://genius.com";
/// A cadeia não espera mais do que isso pelo Genius.
const PRAZO: Duration = Duration::from_secs(3);
/// Até quantas anotações pedir de uma vez.
const ANOTACOES: u32 = 50;

/// O que a comunidade do Genius diz de um trecho da letra.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Significado {
    /// O trecho anotado, como o Genius o recorta.
    pub trecho: String,
    /// A explicação, em texto puro.
    pub texto: String,
}

/// O id da música no Genius: o primeiro resultado da busca com o mesmo título (sem o que vem entre parênteses) e o
/// mesmo artista.
pub(crate) fn musica_do_genius(json: &Value, p: &Pedido) -> Option<u64> {
    let titulo = normalizar(&p.titulo);
    let artista = normalizar(&p.artista);
    json.pointer("/response/sections")?
        .as_array()?
        .iter()
        .filter(|s| s.get("type").and_then(Value::as_str) == Some("song"))
        .flat_map(|s| s.get("hits").and_then(Value::as_array).into_iter().flatten())
        .filter_map(|h| h.get("result"))
        .find(|r| {
            let t = normalizar(r.get("title").and_then(Value::as_str).unwrap_or_default());
            let a = normalizar(r.pointer("/primary_artist/name").and_then(Value::as_str).unwrap_or_default());
            !t.is_empty() && t == titulo && (artista.is_empty() || a == artista || a.contains(&artista))
        })
        .and_then(|r| r.get("id")?.as_u64())
}

/// Desfaz as escapadas de um texto entre aspas simples do JavaScript (`\'`, `\\`, `\/`, `\"`, `\n`).
fn sem_escapadas_do_js(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut letras = texto.chars();
    while let Some(c) = letras.next() {
        if c != '\\' {
            saida.push(c);
            continue;
        }
        match letras.next() {
            Some('n') => saida.push('\n'),
            Some('t') => saida.push('\t'),
            Some(outra) => saida.push(outra),
            None => {}
        }
    }
    saida
}

/// O texto de um HTML: `<br>` vira quebra de linha, as marcas saem e as entidades são resolvidas; linhas vazias saem.
fn texto_do_html(html: &str) -> String {
    let mut texto = String::with_capacity(html.len());
    let mut resto = html;
    while let Some(i) = resto.find('<') {
        texto.push_str(&resto[..i]);
        let Some(f) = resto[i..].find('>') else { break };
        let marca = resto[i + 1..i + f].trim_start_matches('/').to_ascii_lowercase();
        if marca.starts_with("br") || marca.starts_with("p") && !marca.starts_with("pa") {
            texto.push('\n');
        }
        resto = &resto[i + f + 1..];
    }
    texto.push_str(resto);
    sem_entidades(&texto)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// O texto da letra no `embed.js` do Genius: o `JSON.parse('...')` que tem a caixa `rg_embed_body`.
pub(crate) fn texto_do_embed(js: &str) -> Option<String> {
    const ABRE: &str = "JSON.parse('";
    let mut resto = js;
    while let Some(i) = resto.find(ABRE) {
        let depois = &resto[i + ABRE.len()..];
        let fim = depois.find("'))").unwrap_or(depois.len());
        resto = &depois[fim..];
        let Ok(html) = serde_json::from_str::<String>(&sem_escapadas_do_js(&depois[..fim])) else { continue };
        let Some(comeco) = html.find("rg_embed_body") else { continue };
        let corpo = &html[comeco..];
        let corpo = &corpo[corpo.find('>').map_or(0, |f| f + 1)..];
        let corpo = &corpo[..corpo.find("rg_embed_footer").map_or(corpo.len(), |f| corpo[..f].rfind('<').unwrap_or(f))];
        let texto = texto_do_html(corpo);
        if !texto.is_empty() {
            return Some(texto);
        }
    }
    None
}

/// Os significados das anotações (`response.referents[]`): o trecho e o texto da primeira anotação. A descrição da
/// música inteira (`is_description`) fica de fora.
pub(crate) fn significados_de(json: &Value) -> Vec<Significado> {
    json.pointer("/response/referents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| !r.get("is_description").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|r| {
            let trecho = r.get("fragment")?.as_str()?.trim().to_string();
            let texto = r.pointer("/annotations/0/body/plain")?.as_str()?.trim().to_string();
            (!trecho.is_empty() && !texto.is_empty()).then_some(Significado { trecho, texto })
        })
        .collect()
}

impl Cliente {
    fn json_do_genius(&self, caminho: &str) -> Resultado<Option<Value>> {
        let (codigo, corpo) =
            self.chamar(Fonte::Genius, self.agente_rustls.get(&format!("{GENIUS}{caminho}")).timeout(PRAZO), None)?;
        match codigo {
            200 => Ok(serde_json::from_str(&corpo).ok()),
            404 => Ok(None),
            outro => Err(Erro::Rede(format!("o Genius respondeu {outro}"))),
        }
    }

    /// O id da música no Genius, pela busca.
    fn genius_id(&self, p: &Pedido) -> Resultado<Option<u64>> {
        if p.titulo.is_empty() {
            return Ok(None);
        }
        let q = format!("{} {}", p.titulo, p.artista);
        let caminho = format!("/api/search/song?per_page=5&q={}", codificar(&q));
        Ok(self.json_do_genius(&caminho)?.as_ref().and_then(|j| musica_do_genius(j, p)))
    }

    /// O texto do Genius (sem tempos).
    pub fn genius(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        let Some(id) = self.genius_id(p)? else { return Ok(None) };
        let pedido = self.agente_rustls.get(&format!("{GENIUS}/songs/{id}/embed.js")).timeout(PRAZO);
        let (codigo, corpo) = self.chamar(Fonte::Genius, pedido, None)?;
        if codigo != 200 {
            return if codigo == 404 { Ok(None) } else { Err(Erro::Rede(format!("o Genius respondeu {codigo}"))) };
        }
        Ok(texto_do_embed(&corpo).map(|t| Achada {
            simples: Some(t),
            fonte: Some(Fonte::Genius),
            ..Default::default()
        }))
    }

    /// Os significados de cada trecho da música (até 50).
    pub fn significados(&self, p: &Pedido) -> Resultado<Vec<Significado>> {
        let Some(id) = self.genius_id(p)? else { return Ok(Vec::new()) };
        let caminho = format!("/api/referents?song_id={id}&text_format=plain&per_page={ANOTACOES}");
        Ok(self.json_do_genius(&caminho)?.as_ref().map(significados_de).unwrap_or_default())
    }
}

/// O texto para ir num endereço (`%XX` para o que não é letra, número ou `-_.~`).
fn codificar(texto: &str) -> String {
    texto
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;
    use serde_json::json;

    fn pedido(titulo: &str, artista: &str) -> Pedido {
        Pedido { titulo: titulo.into(), artista: artista.into(), ..Default::default() }
    }

    #[test]
    fn acha_a_musica_certa() {
        let busca = json!({"response": {"sections": [{"type": "song", "hits": [
            {"result": {"id": 1, "title": "Canção (Remix)", "primary_artist": {"name": "Outra Banda"}}},
            {"result": {"id": 2, "title": "Canção de Teste", "primary_artist": {"name": "Banda Tal"}}}
        ]}]}});
        assert_eq!(musica_do_genius(&busca, &pedido("canção de teste", "Banda Tal")), Some(2));
        assert_eq!(musica_do_genius(&busca, &pedido("Outra Coisa", "Ninguém")), None);
    }

    #[test]
    fn tira_o_texto_do_embed() {
        let html = r#"<div class='rg_embed_body'><p>Primeira linha<br>Segunda &#x27;linha&#x27;<br/><a href="x">Terceira</a></p></div><div class='rg_embed_footer'>Powered by Genius</div>"#;
        // Como o site faz: o HTML vira um texto JSON, e esse texto vai entre aspas simples do JavaScript.
        let literal = serde_json::to_string(html).expect("json");
        let em_js = literal.replace('\\', "\\\\").replace('\'', "\\'").replace('/', "\\/");
        let js = format!("document.write(JSON.parse('{em_js}'))");
        assert_eq!(texto_do_embed(&js).as_deref(), Some("Primeira linha\nSegunda 'linha'\nTerceira"));
        assert_eq!(texto_do_embed("document.write('nada')"), None);
    }

    #[test]
    fn le_os_significados() {
        let json = json!({"response": {"referents": [
            {"fragment": "um trecho inventado", "is_description": false,
             "annotations": [{"body": {"plain": "O que ele quer dizer."}}]},
            {"fragment": "Sobre a música", "is_description": true,
             "annotations": [{"body": {"plain": "Descrição da música."}}]},
            {"fragment": "sem anotação", "is_description": false, "annotations": []}
        ]}});
        assert_eq!(
            significados_de(&json),
            vec![Significado { trecho: "um trecho inventado".into(), texto: "O que ele quer dizer.".into() }]
        );
    }
}
