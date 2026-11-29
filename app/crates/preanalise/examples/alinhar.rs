//! A prova do modo preciso com música de verdade: a pré-análise de uma faixa, o motor ao vivo sobre o mesmo som (60
//! passos por segundo, como a escuta) e o alinhamento em vários pontos, com o "app" errando a posição. Com uma segunda
//! faixa, ela vira a referência errada (outra música não pode casar).
//!
//! Uso: cargo run --release -p preanalise --example alinhar -- <arquivo, endereço ou resposta.json> [outra faixa]
//! Nada é gravado: o endereço é lido pela rede como o tocador lê.

use analise::{FFT_PRINCIPAL, Motor, PASSO};
use preanalise::alinhar::{Referencia, alinhar};
use preanalise::pista;
use tocador::fonte::Fonte;
use tocador::{Endereco, Origem};

const TAXA: u32 = 48_000;

fn origem(texto: &str) -> Origem {
    // O que o provedor responde a `resolver`, guardado num .json: o endereço com os cabeçalhos.
    if let Some(json) = texto.strip_suffix(".json").map(|_| texto)
        && let Ok(t) = std::fs::read_to_string(json)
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

/// O som em mono, como a pré-análise o soma.
fn mono(texto: &str) -> Option<Vec<f32>> {
    let mut fonte = Fonte::abrir_origem(&origem(texto), TAXA).ok()?;
    let mut estereo = Vec::new();
    while fonte.proximo(&mut estereo) {}
    Some(estereo.as_chunks::<2>().0.iter().map(|q| (q[0] + q[1]) * std::f32::consts::FRAC_1_SQRT_2).collect())
}

/// O fluxo do motor ao vivo em cada passo (o som ao vivo, mais baixo, como sai de um app com o volume no meio).
fn fluxo_ao_vivo(pcm: &[f32]) -> Vec<(f64, [f32; 2])> {
    let mut motor = Motor::new(TAXA as f32);
    let quadros = (pcm.len() as f64 / f64::from(TAXA) / f64::from(PASSO)) as usize;
    let mut janela = vec![0.0f32; FFT_PRINCIPAL];
    let mut saida = Vec::with_capacity(quadros);
    for f in 0..quadros {
        let t = f as f64 * f64::from(PASSO);
        let fim = (t * f64::from(TAXA)) as i64 + 1;
        for (i, v) in janela.iter_mut().enumerate() {
            let p = fim - FFT_PRINCIPAL as i64 + i as i64;
            *v = usize::try_from(p).ok().and_then(|p| pcm.get(p)).map_or(0.0, |s| s * 0.4);
        }
        let b = motor.passo(PASSO, &janela).bandas;
        saida.push((t, [b.flux_low, b.flux_mid + b.flux_high]));
    }
    saida
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(faixa) = args.first() else {
        println!("uso: alinhar <arquivo ou endereço> [outra faixa]");
        return;
    };
    let Some(pcm) = mono(faixa) else {
        println!("não abriu");
        return;
    };
    let duracao = pcm.len() as f64 / f64::from(TAXA);
    let Some(linha) = pista::analisar_pcm(&pcm, TAXA, &|| false) else { return };
    println!("{duracao:.1} s, {} ataques, {:.0} BPM", linha.ataques.len(), linha.bpm);
    let referencia = match args.get(1).and_then(|o| mono(o)) {
        Some(outra) => {
            let Some(l) = pista::analisar_pcm(&outra, TAXA, &|| false) else { return };
            println!("referência: a outra faixa (nada pode casar)");
            Referencia::dos_ataques(&l.ataques, outra.len() as f64 / f64::from(TAXA))
        }
        None => Referencia::dos_ataques(&linha.ataques, duracao),
    };
    let vivo = fluxo_ao_vivo(&pcm);
    let mut p = 15.0;
    while p < duracao - 1.0 {
        let janela: Vec<(f64, [f32; 2])> =
            vivo.iter().filter(|(t, _)| *t > p - 11.0 && *t <= p).map(|(t, v)| (t - p, *v)).collect();
        for (centro, busca, nome) in [(p + 0.4, 3.0, "perto"), (p + 1.3, 3.0, "1,3 s"), (p - 9.0, 20.0, "larga")] {
            match alinhar(&referencia, &janela, centro, busca) {
                Some(a) => println!(
                    "{p:6.1} s  {nome}: achou {:7.2} (erro {:+.3})  correlação {:.2}  contraste {:.2}  único {:.2}  {}",
                    a.instante_s,
                    a.instante_s - p,
                    a.correlacao,
                    a.contraste,
                    a.unicidade,
                    if a.unico() {
                        "único"
                    } else if a.confiavel() {
                        "confia"
                    } else {
                        "não confia"
                    }
                ),
                None => println!("{p:6.1} s  {nome}: sem som"),
            }
        }
        p += 25.0;
    }
}
