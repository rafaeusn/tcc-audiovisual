//! O alinhamento da pré-análise com o som ao vivo (o modo preciso da fase 2).
//!
//! De um lado, os ataques da pré-análise viram duas curvas na grade de [`FPS`]: a dos ataques graves (bumbo) e a dos
//! agudos (caixa, chimbal). Do outro, o fluxo espectral que a escuta mediu nos últimos [`JANELA_S`] segundos, grave e
//! agudo, com o instante de cada passo. A correlação normalizada entre os dois, deslizando a música, diz em que ponto
//! dela o som ao vivo está. Duas curvas porque, com uma só, cada batida casa quase igual: deslocada de uma batida, a
//! caixa cai no lugar do bumbo e deixa de casar. Só contas: quem chama decide quando alinhar e o que fazer com a resposta.

use crate::Ataque;

/// A grade das curvas (amostras por segundo).
pub const FPS: f64 = 50.0;
/// Quanto do som ao vivo entra na comparação.
pub const JANELA_S: f64 = 10.0;
/// A correlação mínima no melhor ponto para confiar.
const CORRELACAO_MINIMA: f32 = 0.3;
/// Quanto o melhor ponto precisa se destacar da correlação típica (sem isso, qualquer ponto serve: não é a música).
const CONTRASTE_MINIMO: f32 = 0.15;
/// Quanto o melhor ponto precisa ganhar do melhor de fora dele para ser o único: música que repete um trecho igual casa
/// igual nas duas vezes, e aí não dá para saber qual é (medido em três músicas: o trecho errado chegou a 0,05).
const UNICIDADE_MINIMA: f32 = 0.06;
/// O "fora do melhor ponto" da unicidade: o próprio pico tem essa largura.
const LARGURA_DO_PICO_S: f64 = 0.2;
/// Quanto cada segundo longe da posição esperada pesa contra um ponto (desempata trechos iguais pelo que o app diz).
const PESO_DA_DISTANCIA: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alinhamento {
    /// O instante da música que soava no instante de referência do ao vivo.
    pub instante_s: f64,
    /// A correlação no melhor ponto (−1 a 1).
    pub correlacao: f32,
    /// O melhor ponto menos a mediana das correlações.
    pub contraste: f32,
    /// O melhor ponto menos o melhor de fora dele (perto de zero: um trecho que se repete, ambíguo).
    pub unicidade: f32,
}

impl Alinhamento {
    /// É a música (casou bem e se destaca do resto).
    pub fn confiavel(&self) -> bool {
        self.correlacao >= CORRELACAO_MINIMA && self.contraste >= CONTRASTE_MINIMO
    }

    /// Além de confiável, nenhum outro ponto casa quase igual.
    pub fn unico(&self) -> bool {
        self.confiavel() && self.unicidade >= UNICIDADE_MINIMA
    }
}

/// As curvas da música: um pulso de 60 ms em cada ataque (o passo da escuta é de uns 16 ms e o ataque ao vivo se
/// espalha), dividido entre o grave e o agudo pela parte grave do ataque.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Referencia {
    pub grave: Vec<f32>,
    pub agudo: Vec<f32>,
}

impl Referencia {
    pub fn dos_ataques(ataques: &[Ataque], duracao_s: f64) -> Self {
        let n = (duracao_s.max(0.0) * FPS).ceil() as usize + 1;
        let (mut grave, mut agudo) = (vec![0.0f32; n], vec![0.0f32; n]);
        for a in ataques {
            let i = (a.t * FPS).round() as isize;
            let g = a.grave.clamp(0.0, 1.0);
            for (d, peso) in [(-1, 0.5), (0, 1.0), (1, 0.5)] {
                let Ok(j) = usize::try_from(i + d) else { continue };
                if let (Some(vg), Some(va)) = (grave.get_mut(j), agudo.get_mut(j)) {
                    *vg = vg.max(a.forca * peso * g);
                    *va = va.max(a.forca * peso * (1.0 - g));
                }
            }
        }
        Self { grave, agudo }
    }
}

/// Uma curva do ao vivo na grade, com a média móvel tirada (sobra o que sobe: os ataques). `None` se faltam amostras
/// em mais da metade da janela.
fn grade(vivo: &[(f64, [f32; 2])], canal: usize) -> Option<Vec<f32>> {
    let n = (JANELA_S * FPS) as usize;
    let mut g = vec![0.0f32; n];
    let mut cobertas = vec![false; n];
    for (t, v) in vivo {
        let k = ((t + JANELA_S) * FPS).floor();
        if !(0.0..n as f64).contains(&k) || !v[canal].is_finite() {
            continue;
        }
        let k = k as usize;
        g[k] = g[k].max(v[canal]);
        cobertas[k] = true;
    }
    if cobertas.iter().filter(|c| **c).count() < n / 2 {
        return None;
    }
    let meia = (0.25 * FPS) as usize;
    let media: Vec<f32> = (0..n)
        .map(|i| {
            let faixa = &g[i.saturating_sub(meia)..(i + meia + 1).min(n)];
            faixa.iter().sum::<f32>() / faixa.len() as f32
        })
        .collect();
    Some(g.iter().zip(&media).map(|(v, m)| (v - m).max(0.0)).collect())
}

/// Média zero e desvio um; falso numa curva parada (silêncio, um canal sem nada).
fn normalizar(x: &[f32], saida: &mut Vec<f32>) -> bool {
    let n = x.len().max(1) as f32;
    let media = x.iter().sum::<f32>() / n;
    let var = x.iter().map(|v| (v - media) * (v - media)).sum::<f32>() / n;
    if var < 1e-10 {
        return false;
    }
    let desvio = var.sqrt();
    saida.clear();
    saida.extend(x.iter().map(|v| (v - media) / desvio));
    true
}

/// A correlação de um canal em cada deslocamento (`None` se o canal ao vivo está parado).
fn correlacoes(referencia: &[f32], vivo: &[f32], base: isize, passos: isize) -> Option<Vec<f32>> {
    let mut v = Vec::new();
    if !normalizar(vivo, &mut v) {
        return None;
    }
    let n = v.len();
    let (mut trecho, mut norm) = (vec![0.0f32; n], Vec::with_capacity(n));
    Some(
        (-passos..=passos)
            .map(|d| {
                let inicio = base + d;
                for (k, t) in trecho.iter_mut().enumerate() {
                    *t = usize::try_from(inicio + k as isize)
                        .ok()
                        .and_then(|j| referencia.get(j))
                        .copied()
                        .unwrap_or(0.0);
                }
                if normalizar(&trecho, &mut norm) {
                    norm.iter().zip(&v).map(|(a, b)| a * b).sum::<f32>() / n as f32
                } else {
                    0.0
                }
            })
            .collect(),
    )
}

/// Em que ponto da música está o ao vivo: procura entre `centro_s − busca_s` e `centro_s + busca_s` (o centro é o
/// que o app diz, ou o relógio). `vivo` é (segundos em relação ao instante de referência, [grave, agudo]). `None` sem
/// som ao vivo bastante (silêncio, captura parada).
pub fn alinhar(referencia: &Referencia, vivo: &[(f64, [f32; 2])], centro_s: f64, busca_s: f64) -> Option<Alinhamento> {
    let passos = (busca_s.max(0.0) * FPS).round() as isize;
    let base = ((centro_s - JANELA_S) * FPS).round() as isize;
    let grave = correlacoes(&referencia.grave, &grade(vivo, 0)?, base, passos);
    let agudo = correlacoes(&referencia.agudo, &grade(vivo, 1)?, base, passos);
    let r: Vec<f32> = match (grave, agudo) {
        (Some(g), Some(a)) => g.iter().zip(&a).map(|(g, a)| (g + a) / 2.0).collect(),
        (Some(c), None) | (None, Some(c)) => c,
        (None, None) => return None,
    };
    let nota = |i: usize| r[i] - PESO_DA_DISTANCIA * ((i as isize - passos).unsigned_abs() as f64 / FPS) as f32;
    let melhor = (0..r.len()).max_by(|&a, &b| nota(a).total_cmp(&nota(b)))?;
    let pico = (LARGURA_DO_PICO_S * FPS) as usize;
    let rival = (0..r.len()).filter(|i| i.abs_diff(melhor) > pico).map(nota).fold(f32::MIN, f32::max);
    let mut ordenadas = r.clone();
    ordenadas.sort_by(f32::total_cmp);
    let mediana = ordenadas[ordenadas.len() / 2];
    Some(Alinhamento {
        instante_s: centro_s + (melhor as isize - passos) as f64 / FPS,
        correlacao: r[melhor],
        contraste: r[melhor] - mediana,
        unicidade: if rival == f32::MIN { 1.0 } else { nota(melhor) - rival },
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    /// Números pseudoaleatórios de um gerador simples (os testes não dependem de sorte).
    struct Sorteio(u64);

    impl Sorteio {
        fn proximo(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) as f32) / (1u64 << 31) as f32
        }
    }

    /// Uma música inventada: ataques em lugares, forças e graves irregulares, como numa música de verdade.
    fn musica(semente: u64, duracao: f64) -> Vec<Ataque> {
        let mut s = Sorteio(semente);
        let mut t = 0.2;
        let mut ataques = Vec::new();
        while t < duracao {
            ataques.push(Ataque { t, forca: 0.2 + 0.8 * s.proximo(), grave: s.proximo() });
            t += 0.12 + 0.5 * f64::from(s.proximo());
        }
        ataques
    }

    /// O ao vivo de uma música que está no instante `agora_s`: o fluxo grave e agudo, 60 vezes por segundo, com ruído.
    fn ao_vivo(ataques: &[Ataque], agora_s: f64, ruido: f32) -> Vec<(f64, [f32; 2])> {
        let mut s = Sorteio(99);
        let mut vivo = Vec::new();
        let mut t = -JANELA_S - 0.5;
        while t <= 0.0 {
            let m = agora_s + t;
            let mut v = [0.05f32, 0.05];
            for a in ataques {
                let p = a.forca * (-((m - a.t) / 0.02).powi(2) as f32).exp();
                v[0] = v[0].max(p * a.grave);
                v[1] = v[1].max(p * (1.0 - a.grave));
            }
            vivo.push((t, [v[0] + ruido * s.proximo(), v[1] + ruido * s.proximo()]));
            t += 1.0 / 60.0;
        }
        vivo
    }

    #[test]
    fn acha_o_ponto_da_musica_perto_do_que_o_app_diz() {
        let ataques = musica(7, 180.0);
        let referencia = Referencia::dos_ataques(&ataques, 180.0);
        let a = alinhar(&referencia, &ao_vivo(&ataques, 47.3, 0.15), 46.0, 3.0).expect("há som");
        assert!((a.instante_s - 47.3).abs() < 0.04, "achou {a:?}");
        assert!(a.unico(), "{a:?}");
    }

    #[test]
    fn acha_mesmo_com_a_introducao_diferente() {
        // O clipe do YouTube tem 12 s a mais de introdução que a gravação do app: a primeira busca é larga.
        let ataques = musica(3, 240.0);
        let referencia = Referencia::dos_ataques(&ataques, 240.0);
        let a = alinhar(&referencia, &ao_vivo(&ataques, 112.0, 0.1), 100.0, 20.0).expect("há som");
        assert!((a.instante_s - 112.0).abs() < 0.04, "achou {a:?}");
        assert!(a.unico());
    }

    #[test]
    fn outra_musica_nao_passa() {
        let referencia = Referencia::dos_ataques(&musica(1, 180.0), 180.0);
        let a = alinhar(&referencia, &ao_vivo(&musica(2, 180.0), 60.0, 0.15), 60.0, 3.0).expect("há som");
        assert!(!a.confiavel(), "uma música diferente casou: {a:?}");
    }

    #[test]
    fn silencio_nao_alinha() {
        let referencia = Referencia::dos_ataques(&musica(1, 60.0), 60.0);
        let parado: Vec<(f64, [f32; 2])> = (0..700).map(|i| (-JANELA_S + f64::from(i) / 60.0, [0.0, 0.0])).collect();
        assert!(alinhar(&referencia, &parado, 30.0, 3.0).is_none());
        assert!(alinhar(&referencia, &[], 30.0, 3.0).is_none(), "sem amostras");
    }

    #[test]
    fn bumbo_e_caixa_desempatam_as_batidas() {
        // Bumbo em toda batida e caixa nas pares: deslocado de uma batida, o agudo desencontra.
        let ataques: Vec<Ataque> = (0..240)
            .flat_map(|i| {
                let t = f64::from(i) * 0.5;
                let caixa = (i % 2 == 1).then_some(Ataque { t: t + 0.01, forca: 0.8, grave: 0.0 });
                std::iter::once(Ataque { t, forca: 1.0, grave: 1.0 }).chain(caixa)
            })
            .collect();
        let referencia = Referencia::dos_ataques(&ataques, 120.0);
        let a = alinhar(&referencia, &ao_vivo(&ataques, 30.0, 0.05), 30.4, 3.0).expect("há som");
        let fora = (a.instante_s - 30.0).rem_euclid(1.0);
        assert!(!(0.04..=0.96).contains(&fora), "caiu fora do compasso: {a:?}");
    }

    #[test]
    fn trecho_repetido_nao_e_unico() {
        // Um compasso de 2 s repetido igual a música toda: casa igual em cada repetição.
        let mut s = Sorteio(5);
        let compasso: Vec<Ataque> = (0..8)
            .map(|i| Ataque { t: f64::from(i) * 0.25 + 0.01, forca: 0.3 + 0.7 * s.proximo(), grave: s.proximo() })
            .collect();
        let ataques: Vec<Ataque> =
            (0..60).flat_map(|c| compasso.iter().map(move |a| Ataque { t: a.t + f64::from(c) * 2.0, ..*a })).collect();
        let referencia = Referencia::dos_ataques(&ataques, 120.0);
        let a = alinhar(&referencia, &ao_vivo(&ataques, 50.0, 0.05), 50.0, 20.0).expect("há som");
        assert!(a.confiavel());
        assert!(!a.unico(), "um trecho que se repete não pode ser único: {a:?}");
    }

    #[test]
    fn as_curvas_dividem_o_ataque_entre_grave_e_agudo() {
        let r = Referencia::dos_ataques(&[Ataque { t: 1.0, forca: 0.8, grave: 0.25 }], 2.0);
        assert_eq!(r.grave.len(), 101);
        assert!((r.grave[50] - 0.2).abs() < 1e-6 && (r.agudo[50] - 0.6).abs() < 1e-6);
        assert!((r.grave[49] - 0.1).abs() < 1e-6);
        assert_eq!(r.agudo[10], 0.0);
    }
}
