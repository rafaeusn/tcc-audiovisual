//! As estações do Radio Browser no formato comum dos provedores (só contas, sem rede: testado).

use provedores::Faixa;
use serde_json::Value;

pub const SERVICO: &str = "radios";
pub const COR: &str = "#0EA5E9";

fn texto(v: &Value, chave: &str) -> Option<String> {
    v.get(chave).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn numero(v: &Value, chave: &str) -> i64 {
    v.get(chave).and_then(Value::as_i64).unwrap_or(0)
}

/// O formato da transmissão, para o decodificador: só os que o Player toca (MP3 e AAC, inclusive o AAC+, de que ele
/// toca a camada básica). HLS, Opus e o resto ficam de fora.
pub fn formato(e: &Value) -> Option<&'static str> {
    if numero(e, "hls") != 0 {
        return None;
    }
    match texto(e, "codec")?.to_ascii_uppercase().as_str() {
        "MP3" => Some("mp3"),
        "AAC" | "AAC+" | "AACP" | "HE-AAC" => Some("aac"),
        _ => None,
    }
}

/// O que vai embaixo do nome: o primeiro gênero (diz mais da rádio), senão o país.
fn legenda(e: &Value) -> Option<String> {
    let genero = texto(e, "tags").and_then(|tags| {
        tags.split(',').map(str::trim).find(|t| !t.is_empty()).map(|t| {
            let mut c = t.chars();
            c.next().map(|p| p.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
    });
    genero.or_else(|| texto(e, "country"))
}

/// Uma estação como faixa (sem duração: é ao vivo). Fica de fora a que o último teste do diretório deu como fora do ar
/// e a de um formato que o Player não toca.
pub fn estacao(e: &Value) -> Option<Faixa> {
    if numero(e, "lastcheckok") != 1 || formato(e).is_none() {
        return None;
    }
    let capa = texto(e, "favicon").filter(|u| u.starts_with("https://") || u.starts_with("http://"));
    Some(Faixa {
        servico: SERVICO.into(),
        id: texto(e, "stationuuid")?,
        titulo: texto(e, "name")?,
        artistas: legenda(e).into_iter().collect(),
        capa,
        ouvidas: e.get("clickcount").and_then(Value::as_u64),
        ..Faixa::default()
    })
}

/// As estações de uma lista, sem repetir o mesmo nome (o diretório tem a mesma rádio cadastrada várias vezes).
pub fn estacoes(v: &Value, limite: usize) -> Vec<Faixa> {
    let mut nomes = std::collections::HashSet::new();
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(estacao)
        .filter(|f| nomes.insert(f.titulo.to_lowercase()))
        .take(limite)
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;
    use serde_json::json;

    fn radio(nome: &str, codec: &str, hls: i64, ok: i64) -> Value {
        json!({"stationuuid": format!("u-{nome}"), "name": nome, "codec": codec, "hls": hls, "lastcheckok": ok,
               "country": "Brazil", "tags": "pop,rock", "favicon": "https://r/x.png", "clickcount": 120})
    }

    #[test]
    fn so_entram_as_que_tocam() {
        let f = estacao(&radio("Jovem Pan", "AAC", 0, 1)).expect("estação");
        assert_eq!((f.servico.as_str(), f.id.as_str(), f.titulo.as_str()), ("radios", "u-Jovem Pan", "Jovem Pan"));
        assert_eq!(
            (f.artistas, f.duracao_s, f.capa.as_deref()),
            (vec!["Pop".to_string()], None, Some("https://r/x.png"))
        );
        assert_eq!(formato(&radio("a", "MP3", 0, 1)), Some("mp3"));
        assert_eq!(formato(&radio("a", "AAC+", 0, 1)), Some("aac"));
        assert_eq!(estacao(&radio("a", "OGG", 0, 1)), None, "formato que o Player não toca");
        assert_eq!(estacao(&radio("a", "AAC", 1, 1)), None, "HLS ao vivo");
        assert_eq!(estacao(&radio("a", "MP3", 0, 0)), None, "fora do ar no último teste");
    }

    #[test]
    fn sem_genero_vale_o_pais_e_o_mesmo_nome_nao_repete() {
        let sem_genero =
            json!({"stationuuid": "u", "name": "X", "codec": "MP3", "lastcheckok": 1, "country": "Brazil"});
        assert_eq!(estacao(&sem_genero).expect("estação").artistas, ["Brazil"]);
        let lista = json!([radio("Mix", "MP3", 0, 1), radio("mix", "MP3", 0, 1), radio("Outra", "MP3", 0, 1)]);
        assert_eq!(estacoes(&lista, 10).len(), 2);
        assert_eq!(estacoes(&lista, 1).len(), 1);
    }
}
