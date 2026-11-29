//! O compasso de músicas de verdade (fase 2, parte 5): a pré-análise de cada faixa e as provas da escolha entre 3 e 4
//! tempos. Para calibrar a regra com valsas e músicas em 4/4.
//!
//! Uso: cargo run --release -p preanalise --example compasso -- <arquivo, endereço ou resposta.json>...
//! Nada é gravado: o endereço é lido pela rede como o tocador lê.

use preanalise::pista;
use tocador::fonte::Fonte;
use tocador::{Endereco, Origem};

const TAXA: u32 = 44_100;

fn origem(texto: &str) -> Origem {
    // O que o provedor responde a `resolver`, guardado num .json: o endereço com os cabeçalhos.
    if texto.ends_with(".json")
        && let Ok(t) = std::fs::read_to_string(texto)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&t)
    {
        let cabecalhos = v["cabecalhos"]
            .as_array()
            .map(|l| l.iter().filter_map(|c| Some((c[0].as_str()?.to_string(), c[1].as_str()?.to_string()))).collect())
            .unwrap_or_default();
        let url = v["url"].as_str().unwrap_or_default().to_string();
        return Origem::Endereco(Endereco {
            url,
            cabecalhos,
            formato: v["formato"].as_str().map(str::to_string),
            partes: Vec::new(),
            duracao_ms: None,
            ao_vivo: false,
        });
    }
    if texto.starts_with("http") { Origem::Endereco(Endereco::novo(texto)) } else { Origem::Arquivo(texto.into()) }
}

fn main() {
    for faixa in std::env::args().skip(1) {
        let Ok(mut fonte) = Fonte::abrir_origem(&origem(&faixa), TAXA) else {
            println!("{faixa}: não abriu");
            continue;
        };
        let mut estereo = Vec::new();
        while fonte.proximo(&mut estereo) {}
        let pcm: Vec<f32> =
            estereo.as_chunks::<2>().0.iter().map(|q| (q[0] + q[1]) * std::f32::consts::FRAC_1_SQRT_2).collect();
        let Some(l) = pista::analisar_pcm(&pcm, TAXA, &|| false) else { continue };
        let m = l.metrica;
        let fortes: Vec<String> = l.batidas.iter().filter(|b| b.forte).take(4).map(|b| format!("{:.2}", b.t)).collect();
        println!(
            "{faixa}: {:.0} BPM, {} tempos (acento {:+.3}, contraste {:+.3}), fortes em {}",
            l.bpm,
            m.tempos,
            m.acento,
            m.contraste,
            fortes.join(", ")
        );
    }
}
