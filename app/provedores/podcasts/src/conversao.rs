//! Os podcasts no formato comum dos provedores: os programas da Apple (busca e paradas) e o feed RSS de cada um
//! (só contas, sem rede: testado).

use provedores::{Detalhe, Faixa, Item, Playlist};
use serde_json::Value;

pub const SERVICO: &str = "podcasts";
pub const COR: &str = "#9333EA";
/// No máximo tantos episódios por programa (os mais novos; há feed com milhares).
pub const EPISODIOS: usize = 300;

fn texto(v: &Value, chave: &str) -> Option<String> {
    v.get(chave).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Um programa da Apple (`results` da busca ou da consulta pelo id). O id é o endereço do feed: sem ele, não há como
/// abrir os episódios.
pub fn programa(r: &Value) -> Option<Playlist> {
    Some(Playlist {
        servico: SERVICO.into(),
        id: texto(r, "feedUrl")?,
        titulo: texto(r, "collectionName").or_else(|| texto(r, "trackName"))?,
        dono: texto(r, "artistName"),
        capa: texto(r, "artworkUrl600").or_else(|| texto(r, "artworkUrl100")),
        quantas: r.get("trackCount").and_then(Value::as_u64).map(|n| n as u32),
        podcast: true,
    })
}

/// Os programas de uma resposta da Apple, na ordem que vieram.
pub fn programas(v: &Value) -> Vec<Item> {
    v.get("results")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(programa).map(Item::Playlist).collect())
        .unwrap_or_default()
}

/// Os ids dos programas de uma parada da Apple (`feed.results[].id`), na ordem dela.
pub fn ids_da_parada(v: &Value) -> Vec<String> {
    v.get("feed")
        .and_then(|f| f.get("results"))
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(|x| texto(x, "id")).collect())
        .unwrap_or_default()
}

/// Os programas da consulta pelos ids, na ordem da parada (a Apple não garante a ordem da resposta).
pub fn na_ordem(consulta: &Value, ids: &[String]) -> Vec<Item> {
    let resultados = consulta.get("results").and_then(Value::as_array).cloned().unwrap_or_default();
    ids.iter()
        .filter_map(|id| {
            resultados
                .iter()
                .find(|r| r.get("collectionId").and_then(Value::as_u64).map(|n| n.to_string()).as_deref() == Some(id))
        })
        .filter_map(programa)
        .map(Item::Playlist)
        .collect()
}

/// A duração de `itunes:duration`: segundos (`5887`) ou `HH:MM:SS` / `MM:SS`.
pub fn duracao(s: &str) -> Option<f64> {
    let partes: Vec<f64> = s.trim().split(':').map(|p| p.trim().parse::<f64>()).collect::<Result<_, _>>().ok()?;
    let total = partes.iter().fold(0.0, |acc, p| acc * 60.0 + p);
    (total > 0.0 && partes.len() <= 3).then_some(total)
}

/// O dia de um `pubDate` (`Fri, 27 Nov 2026 19:32:00 -0000` → `2026-11-27`).
pub fn data(s: &str) -> Option<String> {
    const MESES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let s = s.split_once(',').map_or(s, |(_, resto)| resto);
    let mut p = s.split_whitespace();
    let dia: u8 = p.next()?.parse().ok()?;
    let nome_do_mes = p.next()?.to_ascii_lowercase();
    let mes = MESES.iter().position(|m| nome_do_mes.starts_with(m))? + 1;
    let ano: u16 = p.next()?.parse().ok()?;
    (1..=31).contains(&dia).then(|| format!("{ano:04}-{mes:02}-{dia:02}"))
}

/// O texto sem as marcas de HTML (as descrições dos feeds costumam vir com elas).
pub fn sem_html(s: &str) -> String {
    let mut saida = String::with_capacity(s.len());
    let mut dentro = false;
    for c in s.chars() {
        match c {
            '<' => dentro = true,
            '>' => {
                dentro = false;
                saida.push(' ');
            }
            _ if !dentro => saida.push(c),
            _ => {}
        }
    }
    let saida = saida.replace("&nbsp;", " ").replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'");
    saida.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// O formato pelo fim do endereço (o provedor diz ao decodificador).
pub fn formato(url: &str) -> &'static str {
    let caminho = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    if caminho.ends_with(".m4a") || caminho.ends_with(".mp4") {
        "m4a"
    } else if caminho.ends_with(".aac") {
        "aac"
    } else {
        "mp3"
    }
}

/// Um filho de `no` pelo nome sem o prefixo (`itunes:duration` → `duration`), o primeiro que tem texto.
fn filho<'a>(no: roxmltree::Node<'a, 'a>, nome: &str) -> Option<roxmltree::Node<'a, 'a>> {
    no.children().find(|c| c.is_element() && c.tag_name().name() == nome)
}

fn texto_do(no: roxmltree::Node<'_, '_>, nome: &str) -> Option<String> {
    filho(no, nome).and_then(|c| c.text()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// A imagem de um nó: a do iTunes (`href`) ou a do RSS (`image/url`).
fn imagem(no: roxmltree::Node<'_, '_>) -> Option<String> {
    no.children()
        .filter(|c| c.is_element() && c.tag_name().name() == "image")
        .find_map(|c| c.attribute("href").map(str::to_string).or_else(|| texto_do(c, "url")))
        .filter(|u| u.starts_with("http"))
}

/// O programa e os episódios de um feed RSS. Episódio sem arquivo de áudio (só texto ou vídeo) fica de fora.
pub fn feed(xml: &str, endereco: &str) -> Result<(Detalhe, Vec<Faixa>), String> {
    let doc = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() },
    )
    .map_err(|e| format!("o feed do podcast não deu para ler ({e})"))?;
    let canal = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "channel")
        .ok_or("o feed do podcast não tem programa")?;
    let titulo = texto_do(canal, "title").unwrap_or_else(|| "Podcast".into());
    let autor = texto_do(canal, "author").or_else(|| texto_do(canal, "owner"));
    let capa = imagem(canal);
    let descricao = texto_do(canal, "summary").or_else(|| texto_do(canal, "description")).map(|d| sem_html(&d));
    let itens: Vec<_> = canal.children().filter(|c| c.is_element() && c.tag_name().name() == "item").collect();
    let total = itens.len();
    let episodios: Vec<Faixa> = itens
        .into_iter()
        .filter_map(|item| {
            let anexo = filho(item, "enclosure")?;
            let url = anexo.attribute("url").filter(|u| u.starts_with("http"))?.to_string();
            let tipo = anexo.attribute("type").unwrap_or("audio/mpeg");
            if !tipo.starts_with("audio") {
                return None;
            }
            Some(Faixa {
                servico: SERVICO.into(),
                id: url,
                titulo: texto_do(item, "title")?,
                artistas: autor.clone().into_iter().collect(),
                album: Some(titulo.clone()),
                duracao_s: texto_do(item, "duration").and_then(|d| duracao(&d)),
                capa: imagem(item).or_else(|| capa.clone()),
                data: texto_do(item, "pubDate").and_then(|d| data(&d)),
                ..Faixa::default()
            })
        })
        .take(EPISODIOS)
        .collect();
    let detalhe = Detalhe {
        item: Some(Item::Playlist(Playlist {
            servico: SERVICO.into(),
            id: endereco.to_string(),
            titulo,
            dono: autor.clone(),
            capa,
            quantas: Some(total as u32),
            podcast: true,
        })),
        descricao,
        total: Some(total as u32),
        dono: autor,
        data: episodios.first().and_then(|e| e.data.clone()),
        ..Detalhe::default()
    };
    Ok((detalhe, episodios))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod testes {
    use super::*;
    use serde_json::json;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
<channel>
  <title>NerdCast</title>
  <itunes:author>Jovem Nerd</itunes:author>
  <itunes:image href="https://img/capa.jpg"/>
  <description><![CDATA[<p>O podcast <b>mais</b> antigo&nbsp;do Brasil</p>]]></description>
  <item>
    <title>NerdCast 1000</title>
    <pubDate>Fri, 27 Nov 2026 19:32:00 -0000</pubDate>
    <itunes:duration>01:38:07</itunes:duration>
    <enclosure url="https://pdst.fm/e/ep1000.mp3" length="0" type="audio/mpeg"/>
  </item>
  <item>
    <title>Só um vídeo</title>
    <enclosure url="https://v/ep.mp4" type="video/mp4"/>
  </item>
  <item>
    <title>NerdCast 999</title>
    <pubDate>Fri, 20 Nov 2026 15:15:00 -0000</pubDate>
    <itunes:duration>5887</itunes:duration>
    <itunes:image href="https://img/ep999.jpg"/>
    <enclosure url="https://pdst.fm/e/ep999.m4a?x=1" type="audio/x-m4a"/>
  </item>
</channel>
</rss>"#;

    #[test]
    fn le_o_feed_com_os_episodios_de_audio() {
        let (d, eps) = feed(FEED, "https://feeds/nerdcast").expect("feed");
        let Some(Item::Playlist(p)) = &d.item else { panic!("o programa") };
        assert_eq!((p.titulo.as_str(), p.dono.as_deref(), p.podcast), ("NerdCast", Some("Jovem Nerd"), true));
        assert_eq!((p.id.as_str(), p.capa.as_deref()), ("https://feeds/nerdcast", Some("https://img/capa.jpg")));
        assert_eq!(d.descricao.as_deref(), Some("O podcast mais antigo do Brasil"));
        assert_eq!(eps.len(), 2, "o vídeo fica de fora");
        assert_eq!((eps[0].titulo.as_str(), eps[0].data.as_deref()), ("NerdCast 1000", Some("2026-11-27")));
        assert_eq!(eps[0].duracao_s, Some(5887.0));
        assert_eq!((eps[0].album.as_deref(), eps[0].capa.as_deref()), (Some("NerdCast"), Some("https://img/capa.jpg")));
        assert_eq!((eps[1].duracao_s, eps[1].capa.as_deref()), (Some(5887.0), Some("https://img/ep999.jpg")));
        assert_eq!(formato(&eps[1].id), "m4a");
        assert_eq!(formato(&eps[0].id), "mp3");
        assert!(feed("isto não é xml", "x").is_err());
    }

    #[test]
    fn datas_e_duracoes_dos_feeds() {
        assert_eq!(data("Fri, 27 Nov 2026 19:32:00 -0000").as_deref(), Some("2026-11-27"));
        assert_eq!(data("3 Feb 2025 08:00:00 GMT").as_deref(), Some("2025-02-03"));
        assert_eq!(data("ontem"), None);
        assert_eq!(duracao("38:07"), Some(2287.0));
        assert_eq!(duracao("1:02:03"), Some(3723.0));
        assert_eq!(duracao("abc"), None);
    }

    #[test]
    fn programas_da_busca_e_da_parada_na_ordem() {
        let busca = json!({"results": [
            {"collectionId": 1, "collectionName": "NerdCast", "artistName": "Jovem Nerd", "feedUrl": "https://f/1",
             "artworkUrl600": "https://a/1.jpg", "trackCount": 1746},
            {"collectionId": 2, "collectionName": "Sem feed"}
        ]});
        let itens = programas(&busca);
        assert_eq!(itens.len(), 1, "sem o feed, não há como abrir");
        let Item::Playlist(p) = &itens[0] else { panic!("programa") };
        assert_eq!((p.quantas, p.podcast), (Some(1746), true));
        let parada = json!({"feed": {"results": [{"id": "2"}, {"id": "1"}]}});
        let ids = ids_da_parada(&parada);
        assert_eq!(ids, ["2", "1"]);
        let consulta = json!({"results": [
            {"collectionId": 1, "collectionName": "Um", "feedUrl": "https://f/1"},
            {"collectionId": 2, "collectionName": "Dois", "feedUrl": "https://f/2"}
        ]});
        let ordem: Vec<String> = na_ordem(&consulta, &ids)
            .into_iter()
            .filter_map(|i| if let Item::Playlist(p) = i { Some(p.titulo) } else { None })
            .collect();
        assert_eq!(ordem, ["Dois", "Um"]);
    }
}
