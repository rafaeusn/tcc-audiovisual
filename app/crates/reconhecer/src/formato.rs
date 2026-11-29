//! O formato binário da impressão digital do Shazam (`data:audio/vnd.shazam.sig;base64,...`).
//!
//! Portado do SongRec (<https://github.com/marin-m/SongRec>, `src/core/fingerprinting/signature_format.rs`),
//! GPL-3.0-or-later, de marin-m. Mudanças: nomes em português, escrita direta num `Vec` (sem `byteorder`), e só as
//! taxas que o Player usa; a leitura fica para os testes conferirem a ida e a volta.

use crate::assinatura::{Assinatura, Pico};
use base64::Engine;

const PREFIXO: &str = "data:audio/vnd.shazam.sig;base64,";
const MAGICO_1: u32 = 0xcafe_2580;
const MAGICO_2: u32 = 0x9411_9c00;
const FAIXA_0: u32 = 0x6003_0040;

fn id_da_taxa(taxa: u32) -> Option<u32> {
    match taxa {
        8000 => Some(1),
        11025 => Some(2),
        16000 => Some(3),
        32000 => Some(4),
        44100 => Some(5),
        48000 => Some(6),
        _ => None,
    }
}

fn u32le(saida: &mut Vec<u8>, v: u32) {
    saida.extend_from_slice(&v.to_le_bytes());
}

/// Os bytes da impressão digital. `None` com uma taxa que o Shazam não conhece.
pub fn em_bytes(a: &Assinatura) -> Option<Vec<u8>> {
    let mut b = Vec::new();
    u32le(&mut b, MAGICO_1);
    u32le(&mut b, 0); // o CRC, depois
    u32le(&mut b, 0); // o tamanho menos o cabeçalho, depois
    u32le(&mut b, MAGICO_2);
    for _ in 0..3 {
        u32le(&mut b, 0);
    }
    u32le(&mut b, id_da_taxa(a.taxa_hz)? << 27);
    u32le(&mut b, 0);
    u32le(&mut b, 0);
    u32le(&mut b, a.amostras + (a.taxa_hz as f32 * 0.24) as u32);
    u32le(&mut b, (15 << 19) + 0x40000);
    u32le(&mut b, 0x4000_0000);
    u32le(&mut b, 0); // de novo o tamanho menos o cabeçalho, depois
    for (faixa, picos) in a.faixas.iter().enumerate() {
        if picos.is_empty() {
            continue;
        }
        let mut p = Vec::new();
        let mut passo = 0u32;
        for pico in picos {
            if pico.passo < passo {
                continue;
            }
            if pico.passo - passo >= 255 {
                p.push(0xff);
                u32le(&mut p, pico.passo);
                passo = pico.passo;
            }
            p.push((pico.passo - passo) as u8);
            p.extend_from_slice(&pico.magnitude.to_le_bytes());
            p.extend_from_slice(&pico.bin.to_le_bytes());
            passo = pico.passo;
        }
        u32le(&mut b, FAIXA_0 + faixa as u32);
        u32le(&mut b, p.len() as u32);
        let preenchimento = (4 - p.len() % 4) % 4;
        b.extend_from_slice(&p);
        b.extend(std::iter::repeat_n(0u8, preenchimento));
    }
    let tamanho = (b.len() - 48) as u32;
    b[8..12].copy_from_slice(&tamanho.to_le_bytes());
    b[52..56].copy_from_slice(&tamanho.to_le_bytes());
    let crc = crc32fast::hash(&b[8..]);
    b[4..8].copy_from_slice(&crc.to_le_bytes());
    Some(b)
}

/// O endereço `data:` que vai no pedido ao Shazam.
pub fn em_uri(a: &Assinatura) -> Option<String> {
    Some(format!("{PREFIXO}{}", base64::prelude::BASE64_STANDARD.encode(em_bytes(a)?)))
}

/// Lê de volta os bytes (só para conferir a escrita). `None` se qualquer coisa não bate.
pub fn de_bytes(dados: &[u8]) -> Option<Assinatura> {
    let u32_em = |i: usize| dados.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if dados.len() <= 56 || u32_em(0)? != MAGICO_1 || u32_em(12)? != MAGICO_2 {
        return None;
    }
    if u32_em(8)? as usize != dados.len() - 48 || u32_em(4)? != crc32fast::hash(&dados[8..]) {
        return None;
    }
    let taxa_hz =
        [8000, 11025, 16000, 32000, 44100, 48000].get((u32_em(28)? >> 27).checked_sub(1)? as usize).copied()?;
    let amostras = u32_em(40)?.checked_sub((taxa_hz as f32 * 0.24) as u32)?;
    let mut faixas: [Vec<Pico>; 4] = Default::default();
    let mut i = 56;
    while i < dados.len() {
        let faixa = u32_em(i)?.checked_sub(FAIXA_0)? as usize;
        let tamanho = u32_em(i + 4)? as usize;
        let picos = dados.get(i + 8..i + 8 + tamanho)?;
        let (mut j, mut passo) = (0usize, 0u32);
        while j < picos.len() {
            if picos[j] == 0xff {
                passo = u32::from_le_bytes(picos.get(j + 1..j + 5)?.try_into().ok()?);
                j += 5;
                continue;
            }
            passo = passo.checked_add(u32::from(picos[j]))?;
            let m = picos.get(j + 1..j + 5)?;
            faixas.get_mut(faixa)?.push(Pico {
                passo,
                magnitude: u16::from_le_bytes([m[0], m[1]]),
                bin: u16::from_le_bytes([m[2], m[3]]),
            });
            j += 5;
        }
        i += 8 + tamanho + (4 - tamanho % 4) % 4;
    }
    Some(Assinatura { taxa_hz, amostras, faixas })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    fn exemplo() -> Assinatura {
        let p = |passo, magnitude, bin| Pico { passo, magnitude, bin };
        Assinatura {
            taxa_hz: 16000,
            amostras: 16000 * 3,
            faixas: [
                vec![p(1, 100, 30), p(300, 200, 40)],
                vec![p(2, 110, 60)],
                vec![],
                vec![p(5, 120, 900), p(6, 130, 901)],
            ],
        }
    }

    #[test]
    fn vai_e_volta_pelos_bytes() {
        let bytes = em_bytes(&exemplo()).expect("taxa conhecida");
        assert_eq!(&bytes[0..4], &MAGICO_1.to_le_bytes());
        assert_eq!(bytes.len() % 4, 0);
        assert_eq!(de_bytes(&bytes), Some(exemplo()));
        let uri = em_uri(&exemplo()).expect("taxa conhecida");
        assert!(uri.starts_with(PREFIXO));
    }

    #[test]
    fn bytes_estragados_nao_voltam() {
        let bytes = em_bytes(&exemplo()).expect("taxa conhecida");
        for n in 0..bytes.len() {
            assert!(de_bytes(&bytes[..n]).is_none(), "cortado em {n}");
        }
        let mut errado = bytes.clone();
        errado[60] ^= 1;
        assert!(de_bytes(&errado).is_none(), "o CRC pega");
    }

    #[test]
    fn taxa_desconhecida_nao_vira_assinatura() {
        assert!(em_bytes(&Assinatura { taxa_hz: 22050, ..exemplo() }).is_none());
    }
}
