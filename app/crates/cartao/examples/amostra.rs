//! Salva um cartão de amostra (linhas inventadas) para conferir o desenho: `cargo run -p cartao --example amostra -- <pasta>`.

use cartao::{Capa, Fontes, Formato, Pedido, desenhar};

fn main() {
    let pasta = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let fontes = Fontes::novas(
        vec![
            include_bytes!("../../../recursos/fontes/InstrumentSans-Bold.ttf").to_vec(),
            include_bytes!("../../../recursos/fontes/InstrumentSans-Medium.ttf").to_vec(),
        ],
        true,
    );
    // Uma capa inventada: um degradê laranja.
    let (l, a) = (64u32, 64u32);
    let rgba: Vec<u8> = (0..l * a).flat_map(|i| [230, (i % l * 3) as u8 + 60, 40, 255]).collect();
    for (formato, nome) in [(Formato::Quadrado, "quadrado.png"), (Formato::Story, "story.png")] {
        let p = Pedido {
            linhas: vec![
                "uma linha inventada para o teste".into(),
                "outra linha, um pouco mais comprida, que quebra".into(),
                "日本語のテスト行".into(),
            ],
            titulo: "Canção de Teste".into(),
            artista: "Banda Tal".into(),
            credito: "Letra: LRCLIB".into(),
            capa: Some(Capa { largura: l, altura: a, rgba: rgba.clone() }),
            formato,
        };
        let inicio = std::time::Instant::now();
        match desenhar(&p, &fontes) {
            Ok(png) => {
                let caminho = format!("{pasta}/{nome}");
                let _ = std::fs::write(&caminho, png);
                println!("{caminho} em {:?}", inicio.elapsed());
            }
            Err(e) => println!("falhou: {e}"),
        }
    }
}
