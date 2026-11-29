//! O que o SoundCloud manda, no formato comum dos provedores (só contas, sem rede: testado).

use provedores::{Album, Artista, Detalhe, Faixa, Item, Playlist, Prateleira, TipoDeAlbum};
use serde_json::Value;

pub const SERVICO: &str = "soundcloud";
pub const COR: &str = "#FF5500";

fn texto(v: &Value, chave: &str) -> Option<String> {
    v.get(chave).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// O id (o SoundCloud manda número).
pub fn id_de(v: &Value) -> Option<String> {
    match v.get("id") {
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// A imagem no tamanho grande: o SoundCloud manda a de 100 px (`-large`); a de 500 px tem o mesmo nome com `-t500x500`.
pub fn imagem_grande(url: &str) -> String {
    url.replacen("-large.", "-t500x500.", 1)
}

fn capa_de(v: &Value) -> Option<String> {
    texto(v, "artwork_url").or_else(|| v.get("user").and_then(|u| texto(u, "avatar_url"))).map(|u| imagem_grande(&u))
}

/// O ano de uma data `2001-03-12T00:00:00Z`.
fn ano(data: Option<String>) -> Option<u16> {
    data.and_then(|d| d.get(..4)?.parse().ok())
}

/// Uma faixa. Sem título, é só o id (as listas mandam as primeiras completas e o resto assim): `None`.
pub fn faixa(t: &Value) -> Option<Faixa> {
    let titulo = texto(t, "title")?;
    let id = id_de(t)?;
    let usuario = t.get("user");
    let dono = usuario.and_then(|u| texto(u, "username"));
    let meta = t.get("publisher_metadata");
    // O artista que o selo informou vale mais que o nome de quem enviou (um selo envia de vários artistas).
    let artista = meta.and_then(|m| texto(m, "artist")).or_else(|| dono.clone());
    let artista_id = match (&artista, &dono) {
        (Some(a), Some(d)) if a == d => usuario.and_then(id_de),
        _ => None,
    };
    let duracao = t.get("full_duration").or_else(|| t.get("duration")).and_then(Value::as_f64);
    Some(Faixa {
        servico: SERVICO.into(),
        id,
        isrc: meta.and_then(|m| texto(m, "isrc")),
        titulo,
        artistas: artista.into_iter().collect(),
        artistas_ids: artista_id.into_iter().collect(),
        album: meta.and_then(|m| texto(m, "album_title")),
        duracao_s: duracao.filter(|d| *d > 0.0).map(|d| d / 1000.0),
        capa: capa_de(t),
        ouvidas: t.get("playback_count").and_then(Value::as_u64),
        ..Faixa::default()
    })
}

pub fn artista(u: &Value) -> Option<Artista> {
    Some(Artista {
        servico: SERVICO.into(),
        id: id_de(u)?,
        nome: texto(u, "username")?,
        foto: texto(u, "avatar_url").map(|a| imagem_grande(&a)),
    })
}

/// O tipo de lançamento de uma playlist que é álbum (`set_type`).
fn tipo_de(p: &Value) -> Option<TipoDeAlbum> {
    match p.get("set_type").and_then(Value::as_str).unwrap_or_default() {
        "album" => Some(TipoDeAlbum::Album),
        "ep" => Some(TipoDeAlbum::Ep),
        "single" => Some(TipoDeAlbum::Single),
        "compilation" => Some(TipoDeAlbum::Coletanea),
        _ if p.get("is_album").and_then(Value::as_bool) == Some(true) => Some(TipoDeAlbum::Album),
        _ => None,
    }
}

/// Uma playlist do SoundCloud: um álbum quando ela diz que é (`set_type`), senão uma playlist. As do sistema (as do
/// Início) têm o `urn` como id.
pub fn lista(p: &Value) -> Option<Item> {
    let titulo = texto(p, "title")?;
    let sistema = p.get("kind").and_then(Value::as_str) == Some("system-playlist");
    let id = if sistema { texto(p, "urn")? } else { id_de(p)? };
    let dono = p.get("user").and_then(|u| texto(u, "username"));
    let capa = texto(p, "artwork_url")
        .or_else(|| texto(p, "calculated_artwork_url"))
        .or_else(|| p.get("tracks")?.get(0).and_then(|t| texto(t, "artwork_url")))
        .map(|u| imagem_grande(&u));
    match tipo_de(p).filter(|_| !sistema) {
        Some(tipo) => Some(Item::Album(Album {
            servico: SERVICO.into(),
            id,
            titulo,
            artistas_ids: p.get("user").and_then(id_de).into_iter().collect(),
            artistas: dono.into_iter().collect(),
            ano: ano(texto(p, "release_date").or_else(|| texto(p, "published_at"))),
            capa,
            tipo: Some(tipo),
        })),
        None => Some(Item::Playlist(Playlist {
            servico: SERVICO.into(),
            id,
            titulo,
            dono: if sistema { Some("SoundCloud".into()) } else { dono },
            capa,
            quantas: p.get("track_count").and_then(Value::as_u64).map(|n| n as u32),
            podcast: false,
        })),
    }
}

/// Um item de busca ou de prateleira, pelo `kind`.
pub fn item(v: &Value) -> Option<Item> {
    match v.get("kind").and_then(Value::as_str)? {
        "track" => faixa(v).map(Item::Faixa),
        "user" => artista(v).map(Item::Artista),
        "playlist" | "system-playlist" => lista(v),
        _ => None,
    }
}

/// Os itens de uma `collection`.
pub fn itens(v: &Value) -> Vec<Item> {
    v.get("collection").and_then(Value::as_array).map(|c| c.iter().filter_map(item).collect()).unwrap_or_default()
}

/// As prateleiras do Início (`mixed-selections`): o título de cada seleção e o que ela tem.
pub fn prateleiras(v: &Value) -> Vec<Prateleira> {
    v.get("collection")
        .and_then(Value::as_array)
        .map(|c| {
            c.iter()
                .filter_map(|s| {
                    let titulo = texto(s, "title")?;
                    let itens = s.get("items").map(itens).unwrap_or_default();
                    (!itens.is_empty()).then(|| Prateleira { titulo, itens, ..Prateleira::default() })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Os ids das faixas de uma lista que vieram só com o id (para pedir completas) e as que vieram completas.
pub fn faixas_da_lista(p: &Value) -> (Vec<String>, Vec<Value>) {
    let mut faltam = Vec::new();
    let mut todas = Vec::new();
    for t in p.get("tracks").and_then(Value::as_array).into_iter().flatten() {
        if texto(t, "title").is_none()
            && let Some(id) = id_de(t)
        {
            faltam.push(id);
        }
        todas.push(t.clone());
    }
    (faltam, todas)
}

/// O detalhe de um álbum ou playlist.
pub fn detalhe_da_lista(p: &Value, faixas: usize) -> Detalhe {
    Detalhe {
        item: lista(p),
        descricao: texto(p, "description"),
        total: p.get("track_count").and_then(Value::as_u64).map(|n| n as u32).or(Some(faixas as u32)),
        duracao_s: p.get("duration").and_then(Value::as_f64).filter(|d| *d > 0.0).map(|d| d / 1000.0),
        data: texto(p, "release_date").or_else(|| texto(p, "published_at")).map(|d| d.chars().take(10).collect()),
        gravadora: texto(p, "label_name"),
        tipo: tipo_de(p),
        dono: p.get("user").and_then(|u| texto(u, "username")),
        ..Detalhe::default()
    }
}

/// O detalhe de um artista (a faixa larga do perfil, se há, e os seguidores).
pub fn detalhe_do_artista(u: &Value) -> Detalhe {
    let faixa_larga = u
        .get("visuals")
        .and_then(|v| v.get("visuals"))
        .and_then(Value::as_array)
        .and_then(|v| v.first())
        .and_then(|v| texto(v, "visual_url"));
    Detalhe {
        item: artista(u).map(Item::Artista),
        imagem: faixa_larga,
        descricao: texto(u, "description"),
        seguidores: u.get("followers_count").and_then(Value::as_u64),
        ..Detalhe::default()
    }
}

/// O jeito de tocar uma faixa, entre as `transcodings`.
#[derive(Clone, Debug, PartialEq)]
pub enum Escolha {
    /// Um arquivo inteiro (MP3).
    Progressivo { url: String, formato: &'static str },
    /// Uma lista HLS sem cifra: os pedaços juntos são um arquivo (`m4a` ou `mp3`).
    Hls { url: String, formato: &'static str },
}

/// Por que uma faixa não toca.
#[derive(Clone, Debug, PartialEq)]
pub enum NaoToca {
    /// Só a prévia de 30 s (faixa do SoundCloud Go+).
    Previa,
    /// Bloqueada (no país ou pelo dono).
    Bloqueada,
    /// Só com cifra (DRM): o Player não decifra.
    Cifrada,
}

/// O melhor jeito de tocar: a faixa inteira (`policy` não é `SNIP`), sem cifra; AAC por HLS antes, depois MP3
/// progressivo, depois MP3 por HLS.
pub fn escolher(t: &Value) -> Result<Escolha, NaoToca> {
    match t.get("policy").and_then(Value::as_str) {
        Some("SNIP") => return Err(NaoToca::Previa),
        Some("BLOCK") => return Err(NaoToca::Bloqueada),
        _ => {}
    }
    let lista: Vec<&Value> = t
        .get("media")
        .and_then(|m| m.get("transcodings"))
        .and_then(Value::as_array)
        .map(|v| v.iter().filter(|x| x.get("snipped").and_then(Value::as_bool) != Some(true)).collect())
        .unwrap_or_default();
    let de = |x: &Value| {
        let f = x.get("format");
        let protocolo = f.and_then(|f| texto(f, "protocol")).unwrap_or_default();
        let tipo = f.and_then(|f| texto(f, "mime_type")).unwrap_or_default();
        (protocolo, tipo, texto(x, "url").unwrap_or_default())
    };
    let mut melhor: Option<(u8, Escolha)> = None;
    let mut cifrada = false;
    for x in lista {
        let (protocolo, tipo, url) = de(x);
        if url.is_empty() {
            continue;
        }
        let candidata = match (protocolo.as_str(), tipo.as_str()) {
            ("hls", t) if t.starts_with("audio/mp4") => (0, Escolha::Hls { url, formato: "m4a" }),
            ("progressive", t) if t.starts_with("audio/mpeg") => (1, Escolha::Progressivo { url, formato: "mp3" }),
            ("hls", t) if t.starts_with("audio/mpeg") => (2, Escolha::Hls { url, formato: "mp3" }),
            (p, _) if p.contains("encrypted") => {
                cifrada = true;
                continue;
            }
            _ => continue,
        };
        if melhor.as_ref().is_none_or(|(n, _)| candidata.0 < *n) {
            melhor = Some(candidata);
        }
    }
    match melhor {
        Some((_, e)) => Ok(e),
        None if cifrada => Err(NaoToca::Cifrada),
        None => Err(NaoToca::Bloqueada),
    }
}

/// Os endereços de uma lista HLS, em ordem: o `EXT-X-MAP` (o começo do MP4) e cada pedaço. Com `EXT-X-KEY` (cifra),
/// `None`: o Player não decifra.
pub fn partes_do_hls(lista: &str) -> Option<Vec<String>> {
    let mut partes = Vec::new();
    for linha in lista.lines().map(str::trim) {
        if linha.starts_with("#EXT-X-KEY") && !linha.contains("METHOD=NONE") {
            return None;
        }
        if let Some(resto) = linha.strip_prefix("#EXT-X-MAP:") {
            let uri = resto.split("URI=\"").nth(1)?.split('"').next()?;
            partes.push(uri.to_string());
        } else if !linha.starts_with('#') && !linha.is_empty() {
            partes.push(linha.to_string());
        }
    }
    (!partes.is_empty()).then_some(partes)
}

/// O `client_id` nos scripts do site (`client_id:"…"` com 32 letras e números).
pub fn client_id_no_texto(js: &str) -> Option<String> {
    let mut resto = js;
    while let Some(i) = resto.find("client_id") {
        resto = &resto[i + "client_id".len()..];
        let depois = resto.trim_start_matches([' ', ':', '=']).trim_start();
        if let Some(valor) = depois.strip_prefix('"') {
            let id: String = valor.chars().take_while(|c| *c != '"').collect();
            if id.len() == 32 && id.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Some(id);
            }
        }
    }
    None
}

/// Os scripts da página inicial do site, onde o `client_id` mora (o último costuma ser o que tem).
pub fn scripts_da_pagina(html: &str) -> Vec<String> {
    html.split("<script crossorigin src=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .filter(|u| u.starts_with("https://") && u.ends_with(".js"))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod testes {
    use super::*;
    use serde_json::json;

    fn faixa_json() -> Value {
        json!({
            "kind": "track", "id": 38443740, "title": "Headhunterz - Dragonborn", "duration": 335040,
            "artwork_url": "https://i1.sndcdn.com/artworks-abc-large.jpg", "playback_count": 1200,
            "user": {"id": 12951100, "username": "Epic hardstyle", "avatar_url": "https://i1.sndcdn.com/avatars-x-large.jpg"},
            "publisher_metadata": {"artist": "Headhunterz", "isrc": "NLF711300123", "album_title": "Sacrifice"},
            "policy": "ALLOW",
            "media": {"transcodings": [
                {"url": "https://api-v2/a/hls", "preset": "aac_160k", "snipped": false,
                 "format": {"protocol": "hls", "mime_type": "audio/mp4; codecs=\"mp4a.40.2\""}},
                {"url": "https://api-v2/a/prog", "preset": "mp3_0_1", "snipped": false,
                 "format": {"protocol": "progressive", "mime_type": "audio/mpeg"}}
            ]}
        })
    }

    #[test]
    fn faixa_com_o_artista_do_selo_e_a_capa_grande() {
        let f = faixa(&faixa_json()).expect("faixa");
        assert_eq!((f.id.as_str(), f.titulo.as_str()), ("38443740", "Headhunterz - Dragonborn"));
        assert_eq!(f.artistas, ["Headhunterz"], "o artista do selo, não quem enviou");
        assert!(f.artistas_ids.is_empty(), "o id é de quem enviou, que não é o artista");
        assert_eq!(f.capa.as_deref(), Some("https://i1.sndcdn.com/artworks-abc-t500x500.jpg"));
        assert_eq!((f.isrc.as_deref(), f.album.as_deref()), (Some("NLF711300123"), Some("Sacrifice")));
        assert!(f.duracao_s.is_some_and(|d| (d - 335.04).abs() < 1e-9));
        assert_eq!(f.ouvidas, Some(1200));
        // Quem enviou é o artista: o id vale.
        let propria = json!({"id": 1, "title": "x", "user": {"id": 7, "username": "Eu"}});
        assert_eq!(faixa(&propria).expect("faixa").artistas_ids, ["7"]);
        assert_eq!(faixa(&json!({"id": 9, "kind": "track"})), None, "só o id: vem depois");
    }

    #[test]
    fn albuns_playlists_e_as_do_sistema() {
        let album = json!({"kind": "playlist", "id": 5, "title": "Discovery", "set_type": "album",
            "release_date": "2001-03-12T00:00:00Z", "user": {"id": 2, "username": "Daft Punk"}});
        let Some(Item::Album(a)) = item(&album) else { panic!("álbum") };
        assert_eq!(
            (a.ano, a.tipo, a.artistas_ids.as_slice()),
            (Some(2001), Some(TipoDeAlbum::Album), &["2".to_string()][..])
        );
        let lista_comum = json!({"kind": "playlist", "id": 6, "title": "Mix", "set_type": "", "track_count": 30,
            "user": {"username": "Fulano"}});
        let Some(Item::Playlist(p)) = item(&lista_comum) else { panic!("playlist") };
        assert_eq!((p.dono.as_deref(), p.quantas), (Some("Fulano"), Some(30)));
        let sistema = json!({"kind": "system-playlist", "urn": "soundcloud:system-playlists:trending-by-genre:trap",
            "title": "Trap", "calculated_artwork_url": "https://i1.sndcdn.com/a-large.jpg"});
        let Some(Item::Playlist(s)) = item(&sistema) else { panic!("do sistema") };
        assert_eq!(s.id, "soundcloud:system-playlists:trending-by-genre:trap");
        assert_eq!(s.dono.as_deref(), Some("SoundCloud"));
    }

    #[test]
    fn prateleiras_do_inicio_e_faixas_que_faltam() {
        let inicio = json!({"collection": [
            {"title": "Curated by SoundCloud", "items": {"collection": [{"kind": "playlist", "id": 1, "title": "A"}]}},
            {"title": "Vazia", "items": {"collection": []}}
        ]});
        let p = prateleiras(&inicio);
        assert_eq!((p.len(), p[0].titulo.as_str(), p[0].itens.len()), (1, "Curated by SoundCloud", 1));
        let lista = json!({"tracks": [faixa_json(), {"id": 77, "kind": "track"}, {"id": 78, "kind": "track"}]});
        let (faltam, todas) = faixas_da_lista(&lista);
        assert_eq!((faltam, todas.len()), (vec!["77".to_string(), "78".to_string()], 3));
    }

    #[test]
    fn escolhe_o_aac_inteiro_e_recusa_previa_e_cifra() {
        assert_eq!(escolher(&faixa_json()), Ok(Escolha::Hls { url: "https://api-v2/a/hls".into(), formato: "m4a" }));
        let mut previa = faixa_json();
        previa["policy"] = json!("SNIP");
        assert_eq!(escolher(&previa), Err(NaoToca::Previa));
        let cifrada = json!({"policy": "ALLOW", "media": {"transcodings": [
            {"url": "u", "format": {"protocol": "ctr-encrypted-hls", "mime_type": "audio/mp4"}}]}});
        assert_eq!(escolher(&cifrada), Err(NaoToca::Cifrada));
        let so_mp3 = json!({"policy": "ALLOW", "media": {"transcodings": [
            {"url": "h", "format": {"protocol": "hls", "mime_type": "audio/mpeg"}},
            {"url": "p", "format": {"protocol": "progressive", "mime_type": "audio/mpeg"}}]}});
        assert_eq!(escolher(&so_mp3), Ok(Escolha::Progressivo { url: "p".into(), formato: "mp3" }));
    }

    #[test]
    fn le_a_lista_hls_e_recusa_a_cifrada() {
        let lista = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-MAP:URI=\"https://s/init.mp4?x=1\"\n#EXTINF:10.0,\nhttps://s/d0.m4s?x=1\n#EXTINF:9.9,\nhttps://s/d1.m4s?x=1\n#EXT-X-ENDLIST\n";
        assert_eq!(
            partes_do_hls(lista).expect("partes"),
            ["https://s/init.mp4?x=1", "https://s/d0.m4s?x=1", "https://s/d1.m4s?x=1"]
        );
        let cifrada = "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n#EXTINF:10,\nhttps://s/d0\n";
        assert_eq!(partes_do_hls(cifrada), None);
    }

    #[test]
    fn acha_o_client_id_nos_scripts() {
        let html = r#"<script crossorigin src="https://a-v2.sndcdn.com/assets/0-a.js"></script><script crossorigin src="https://a-v2.sndcdn.com/assets/50-b.js"></script>"#;
        assert_eq!(scripts_da_pagina(html).len(), 2);
        let js = r#"x={client_id:"short"},y={client_id:"AbCdEfGhIjKlMnOpQrStUvWxYz012345",env:"production"}"#;
        assert_eq!(client_id_no_texto(js).as_deref(), Some("AbCdEfGhIjKlMnOpQrStUvWxYz012345"));
        assert_eq!(client_id_no_texto("nada aqui"), None);
    }
}
