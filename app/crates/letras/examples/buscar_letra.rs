//! Teste manual das fontes de letra: pergunta a cada fonte e à cadeia e mostra de onde veio, como é sincronizada e
//! quantas linhas tem (nunca o texto da letra).
//!
//! `cargo run -p letras --example buscar_letra -- "<título>" "<artista>" "<álbum>" <segundos> [id do vídeo] [--fonte <chave>]
//! [--spotify <id>]`

use letras::{Achada, Cliente, Fonte, Pedido};

fn resumo(a: &Option<Achada>) -> String {
    match a {
        None => "não tem".into(),
        Some(a) => {
            let tipo = match a.nota() {
                3 => "palavra por palavra",
                2 if a.instrumental => "instrumental",
                2 => "por linha",
                1 => "só o texto",
                _ => "vazia",
            };
            format!("{tipo}, {} linhas, idioma {:?}", a.linhas(), a.idioma)
        }
    }
}

/// O valor depois de `--<nome>`, tirando os dois da lista.
fn opcao(a: &mut Vec<String>, nome: &str) -> Option<String> {
    let i = a.iter().position(|x| x == nome)?;
    let valor = a.get(i + 1).cloned();
    a.drain(i..(i + 2).min(a.len()));
    valor
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let so = opcao(&mut a, "--fonte").and_then(|c| Fonte::da_chave(&c));
    let spotify_id = opcao(&mut a, "--spotify");
    let pedido = Pedido {
        titulo: a.first().cloned().unwrap_or_default(),
        artista: a.get(1).cloned().unwrap_or_default(),
        album: a.get(2).cloned().unwrap_or_default(),
        duracao_s: a.get(3).and_then(|d| d.parse().ok()),
        video_id: a.get(4).cloned(),
        spotify_id,
    };
    let cliente = match Cliente::novo() {
        Ok(c) => c,
        Err(e) => return eprintln!("sem cliente: {e}"),
    };
    let fontes: Vec<Fonte> = match so {
        Some(f) => vec![f],
        None => Fonte::TODAS.into_iter().filter(|f| !f.do_provedor()).collect(),
    };
    for &f in &fontes {
        match cliente.perguntar(f, &pedido) {
            Ok(achada) => println!("{}: {}", f.nome(), resumo(&achada)),
            Err(e) => println!("{}: falhou ({e})", f.nome()),
        }
    }
    if fontes.contains(&Fonte::Genius) {
        match cliente.significados(&pedido) {
            Ok(s) => println!("Genius: {} significados", s.len()),
            Err(e) => println!("Genius, significados: falhou ({e})"),
        }
    }
    if so.is_some() {
        return;
    }
    match cliente.em_cadeia(&pedido, &fontes, false) {
        Ok(c) => {
            println!(
                "cadeia: {} (de {:?})",
                resumo(&c.melhor),
                c.melhor.as_ref().and_then(|a| a.fonte).map(Fonte::nome)
            );
            // A tradução para o português: só quantas linhas voltaram traduzidas (nunca o texto).
            let linhas: Vec<String> = c
                .melhor
                .as_ref()
                .and_then(|a| a.sincronizada.as_deref())
                .map(|l| letras::ler_lrc(l).into_iter().map(|l| l.texto).collect())
                .unwrap_or_default();
            if !linhas.is_empty() {
                match cliente.traduzir(&linhas, "pt", pedido.video_id.as_deref()) {
                    Ok(t) => println!("tradução: {} de {} linhas traduzidas", t.iter().flatten().count(), t.len()),
                    Err(e) => println!("tradução: falhou ({e})"),
                }
            }
        }
        Err(e) => println!("cadeia: falhou ({e})"),
    }
}
