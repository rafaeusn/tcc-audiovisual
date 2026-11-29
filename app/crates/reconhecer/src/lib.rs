//! Reconhecer a música pelo som (fase 2, parte 3): a impressão digital de uns 12 s do que a escuta ouviu e o pedido
//! ao Shazam, como o SongRec faz (GPL-3.0-or-later; os arquivos portados dizem de onde vieram). Devolve título,
//! artista, álbum, ISRC, capa e onde o trecho começa na música.

pub mod assinatura;
pub mod formato;
pub mod shazam;

pub use assinatura::TAXA;
pub use shazam::{Falha, Reconhecida};

/// Quanto som o reconhecimento quer (o SongRec usa 12 s).
pub const SEGUNDOS: usize = 12;

/// Reconhece um trecho mono a 16 kHz. `Ok(None)`: o Shazam não achou a música (ou o trecho é silêncio).
pub fn reconhecer(som: &[f32]) -> Result<Option<Reconhecida>, Falha> {
    let assinatura = assinatura::assinar(som);
    if assinatura.faixas.iter().all(Vec::is_empty) {
        return Ok(None);
    }
    shazam::perguntar(&assinatura)
}

/// Passa o som de uma taxa qualquer para 16 kHz, aos poucos (a escuta entrega pedaços): a média de cada janela de
/// saída, que já tira o que passaria de 8 kHz o bastante para a impressão digital (ela olha só até 5,5 kHz).
#[derive(Clone, Debug)]
pub struct ParaDezesseis {
    passo: f64,
    fase: f64,
    soma: f32,
    quantas: u32,
}

impl ParaDezesseis {
    pub fn novo(taxa: u32) -> Self {
        Self { passo: f64::from(TAXA) / f64::from(taxa.max(1)), fase: 0.0, soma: 0.0, quantas: 0 }
    }

    /// Empurra amostras na taxa de origem; as de 16 kHz saem em `saida`.
    pub fn empurrar(&mut self, entrada: &[f32], mut saida: impl FnMut(f32)) {
        for &v in entrada {
            self.soma += v;
            self.quantas += 1;
            self.fase += self.passo;
            if self.fase >= 1.0 {
                self.fase -= 1.0;
                saida(self.soma / self.quantas as f32);
                self.soma = 0.0;
                self.quantas = 0;
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn de_48_para_16_sai_um_terco_com_a_media() {
        let mut r = ParaDezesseis::novo(48_000);
        let mut saida = Vec::new();
        r.empurrar(&[0.3, 0.3, 0.3, 0.6, 0.6, 0.6], |v| saida.push(v));
        r.empurrar(&[1.0, 1.0, 1.0], |v| saida.push(v));
        assert_eq!(saida.len(), 3);
        assert!((saida[0] - 0.3).abs() < 1e-6 && (saida[1] - 0.6).abs() < 1e-6 && (saida[2] - 1.0).abs() < 1e-6);
        let mut r = ParaDezesseis::novo(44_100);
        let mut n = 0;
        r.empurrar(&vec![0.0; 44_100], |_| n += 1);
        assert!((15_999..=16_001).contains(&n), "{n}");
    }

    #[test]
    fn silencio_nem_pergunta() {
        assert_eq!(reconhecer(&vec![0.0; TAXA as usize * SEGUNDOS]), Ok(None));
    }
}
