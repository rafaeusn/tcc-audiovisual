//! A prova do reconhecimento com música de verdade: 12 s de uma faixa (a partir de um instante), a impressão digital e
//! o pedido ao Shazam. Nada é gravado: o endereço é lido pela rede como o tocador lê.
//!
//! Uso: cargo run -p reconhecer --example reconhecer -- <arquivo, endereço ou resposta.json do provedor> [segundo]

use reconhecer::{ParaDezesseis, SEGUNDOS, TAXA};
use tocador::fonte::Fonte;
use tocador::{Endereco, Origem};

fn origem(texto: &str) -> Origem {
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(faixa) = args.first() else {
        println!("uso: reconhecer <arquivo, endereço ou resposta.json> [segundo]");
        return;
    };
    let inicio: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60.0);
    let taxa = 48_000u32;
    let Ok(mut fonte) = Fonte::abrir_origem(&origem(faixa), taxa) else {
        println!("não abriu");
        return;
    };
    let (pular, querer) = ((inicio * f64::from(taxa)) as usize, SEGUNDOS * taxa as usize);
    let mut estereo = Vec::new();
    let mut mono = Vec::new();
    while mono.len() < pular + querer && fonte.proximo(&mut estereo) {
        mono.extend(estereo.as_chunks::<2>().0.iter().map(|q| (q[0] + q[1]) * 0.5));
        estereo.clear();
    }
    let trecho = &mono[pular.min(mono.len())..(pular + querer).min(mono.len())];
    let mut dezesseis = Vec::new();
    ParaDezesseis::novo(taxa).empurrar(trecho, |v| dezesseis.push(v));
    println!("{:.1} s de som a {TAXA} Hz, a partir de {inicio:.0} s", dezesseis.len() as f64 / f64::from(TAXA));
    let a = reconhecer::assinatura::assinar(&dezesseis);
    println!("picos por faixa: {:?}", a.faixas.iter().map(Vec::len).collect::<Vec<_>>());
    match reconhecer::reconhecer(&dezesseis) {
        Ok(Some(r)) => println!(
            "{} — {} | álbum {:?} | ISRC {:?} | o trecho começa em {:?} s | capa {}",
            r.titulo,
            r.artista,
            r.album,
            r.isrc,
            r.inicio_s,
            r.capa.is_some()
        ),
        Ok(None) => println!("o Shazam não achou"),
        Err(e) => println!("falhou: {e}"),
    }
}
