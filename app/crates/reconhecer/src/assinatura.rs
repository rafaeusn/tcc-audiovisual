//! A impressão digital do som, como o Shazam a espera.
//!
//! Portado do SongRec (<https://github.com/marin-m/SongRec>, `src/core/fingerprinting/algorithm.rs`), GPL-3.0-or-later,
//! de marin-m. Mudanças: nomes em português, a janela de Hann calculada em vez da tabela, a FFT reaproveitada entre os
//! passos, e sem `unwrap`/`assert` (um pico estranho é pulado em vez de derrubar o app).
//!
//! O som entra mono a 16 kHz. A cada 128 amostras, uma FFT de 2048 pontos com a janela de Hann; os picos de cada FFT
//! são espalhados no tempo e na frequência, e um pico que é o maior da vizinhança vira um ponto da impressão digital,
//! guardado numa de quatro faixas de frequência (250 Hz a 5,5 kHz).

use realfft::RealFftPlanner;
use realfft::num_complex::Complex;

/// A taxa do som que entra.
pub const TAXA: u32 = 16_000;
const N: usize = 2048;
const BINS: usize = N / 2 + 1;

/// Um ponto da impressão digital.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pico {
    /// Em que passo (de 128 amostras) ele aparece.
    pub passo: u32,
    pub magnitude: u16,
    /// A frequência, em 1/64 de bin.
    pub bin: u16,
}

/// A impressão digital: os picos de cada faixa de frequência, e quanto som ela cobre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Assinatura {
    pub taxa_hz: u32,
    pub amostras: u32,
    pub faixas: [Vec<Pico>; 4],
}

/// A janela de Hann de 2050 pontos sem as pontas (os zeros): a mesma tabela do SongRec.
fn hann() -> Vec<f32> {
    (1..=N).map(|n| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / (N as f64 + 1.0)).cos()) as f32).collect()
}

struct Gerador {
    anel: Vec<i16>,
    indice: usize,
    janela: Vec<f32>,
    entrada: Vec<f32>,
    saida: Vec<Complex<f32>>,
    fft: std::sync::Arc<dyn realfft::RealToComplex<f32>>,
    ffts: Vec<[f32; BINS]>,
    ffts_indice: u8,
    espalhadas: Vec<[f32; BINS]>,
    espalhadas_indice: u8,
    feitas: u32,
    assinatura: Assinatura,
}

/// A impressão digital de um trecho mono a 16 kHz (o Shazam reconhece bem com uns 12 s).
pub fn assinar(som: &[f32]) -> Assinatura {
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N);
    let mut g = Gerador {
        anel: vec![0; N],
        indice: 0,
        janela: hann(),
        entrada: vec![0.0; N],
        saida: vec![Complex::new(0.0, 0.0); BINS],
        fft,
        ffts: vec![[0.0; BINS]; 256],
        ffts_indice: 0,
        espalhadas: vec![[0.0; BINS]; 256],
        espalhadas_indice: 0,
        feitas: 0,
        assinatura: Assinatura { taxa_hz: TAXA, amostras: som.len() as u32, faixas: Default::default() },
    };
    // Como o SongRec: o som em inteiros de 16 bits.
    let inteiros: Vec<i16> = som.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
    for bloco in inteiros.as_chunks::<128>().0 {
        g.fft(bloco);
        g.espalhar();
        g.feitas += 1;
        if g.feitas >= 46 {
            g.reconhecer_picos();
        }
    }
    g.assinatura
}

impl Gerador {
    fn fft(&mut self, bloco: &[i16]) {
        self.anel[self.indice..self.indice + 128].copy_from_slice(bloco);
        self.indice = (self.indice + 128) & (N - 1);
        for (i, m) in self.janela.iter().enumerate() {
            self.entrada[i] = f32::from(self.anel[(i + self.indice) & (N - 1)]) * m;
        }
        if self.fft.process(&mut self.entrada, &mut self.saida).is_err() {
            return;
        }
        let resultado = &mut self.ffts[self.ffts_indice as usize];
        for (r, c) in resultado.iter_mut().zip(self.saida.iter()) {
            *r = ((c.re * c.re + c.im * c.im) / (1 << 17) as f32).max(0.000_000_000_1);
        }
        self.ffts_indice = self.ffts_indice.wrapping_add(1);
    }

    fn espalhar(&mut self) {
        let mut espalhada = self.ffts[self.ffts_indice.wrapping_sub(1) as usize];
        // Na frequência.
        for p in 0..=BINS - 3 {
            espalhada[p] = espalhada[p].max(espalhada[p + 1]).max(espalhada[p + 2]);
        }
        self.espalhadas[self.espalhadas_indice as usize] = espalhada;
        // No tempo: as três FFTs de antes ficam com o maior.
        for antes in [1u8, 3, 6] {
            let outra = &mut self.espalhadas[self.espalhadas_indice.wrapping_sub(antes) as usize];
            for p in 0..BINS {
                outra[p] = outra[p].max(espalhada[p]);
            }
        }
        self.espalhadas_indice = self.espalhadas_indice.wrapping_add(1);
    }

    fn reconhecer_picos(&mut self) {
        let fft_46 = &self.ffts[self.ffts_indice.wrapping_sub(46) as usize];
        let fft_49 = &self.espalhadas[self.espalhadas_indice.wrapping_sub(49) as usize];
        for bin in 10..=1014usize {
            let v = fft_46[bin];
            // Grande o bastante, e o maior na frequência...
            if v < 1.0 / 64.0 || v < fft_49[bin - 1] {
                continue;
            }
            let vizinho = [-10i32, -7, -4, -3, 1, 2, 5, 8]
                .iter()
                .map(|d| fft_49[(bin as i32 + d) as usize])
                .fold(0.0f32, f32::max);
            if v <= vizinho {
                continue;
            }
            // ... e no tempo.
            let no_tempo = [-53i32, -45, 165, 172, 179, 186, 193, 200, 214, 221, 228, 235, 242, 249]
                .iter()
                .map(|d| self.espalhadas[((i32::from(self.espalhadas_indice) + d) & 255) as usize][bin - 1])
                .fold(vizinho, f32::max);
            if v <= no_tempo {
                continue;
            }
            let magnitude = |x: f32| x.ln().max(1.0 / 64.0) * 1477.3 + 6144.0;
            let (antes, agora, depois) = (magnitude(fft_46[bin - 1]), magnitude(v), magnitude(fft_46[bin + 1]));
            let variacao_1 = agora * 2.0 - antes - depois;
            if variacao_1 <= 0.0 {
                continue;
            }
            let variacao_2 = (depois - antes) * 32.0 / variacao_1;
            let bin_corrigido = ((bin as i32 * 64) + variacao_2 as i32) as u16;
            let hz = f32::from(bin_corrigido) * (TAXA as f32 / 2.0 / 1024.0 / 64.0);
            let faixa = match hz as i32 {
                250..=519 => 0,
                520..=1449 => 1,
                1450..=3499 => 2,
                3500..=5500 => 3,
                _ => continue,
            };
            self.assinatura.faixas[faixa].push(Pico {
                passo: self.feitas - 46,
                magnitude: agora as u16,
                bin: bin_corrigido,
            });
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_janela_e_a_mesma_tabela_do_songrec() {
        let h = hann();
        assert_eq!(h.len(), 2048);
        // Os valores da tabela do SongRec (`hanning.rs`).
        assert!((h[0] - 0.000_002_350_8).abs() < 1e-9);
        assert!((h[1] - 0.000_009_403_2).abs() < 1e-9);
        assert!((h[1023] - 1.0).abs() < 1e-5 && (h[1024] - 1.0).abs() < 1e-5);
        assert!((h[2047] - h[0]).abs() < 1e-9, "simétrica");
    }

    #[test]
    fn silencio_nao_tem_picos_e_tons_tem() {
        let silencio = assinar(&vec![0.0; TAXA as usize * 3]);
        assert!(silencio.faixas.iter().all(Vec::is_empty));
        assert_eq!(silencio.amostras, TAXA * 3);
        // Três tons que mudam a cada meio segundo: picos nas faixas deles, em ordem de passo.
        let som: Vec<f32> = (0..TAXA as usize * 4)
            .map(|i| {
                let t = i as f32 / TAXA as f32;
                let hz = [440.0, 880.0, 2000.0, 4000.0][(t * 2.0) as usize % 4];
                0.5 * (2.0 * std::f32::consts::PI * hz * t).sin()
            })
            .collect();
        let a = assinar(&som);
        assert!(
            a.faixas.iter().filter(|f| !f.is_empty()).count() >= 3,
            "{:?}",
            a.faixas.iter().map(Vec::len).collect::<Vec<_>>()
        );
        for faixa in &a.faixas {
            assert!(faixa.windows(2).all(|p| p[0].passo <= p[1].passo));
        }
    }
}
