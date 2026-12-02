//! A bolinha que pula de palavra em palavra na letra em tela cheia (como a do MixMusic, `docs/lyrics.md`): espera na
//! palavra cantada, pula num arco e pousa quando a seguinte começa, achatando e soltando um anel. Nas pausas, vai da última
//! palavra à primeira da linha seguinte, se der tempo. Só a conta: quem desenha é `ui::letra_cheia`.

/// O raio da bolinha, em pixels.
pub const RAIO: f32 = 6.0;
/// O espaço entre a bolinha parada e o topo das letras.
const FOLGA: f32 = 2.0;
/// O pulo mais longo (o mais curto é 60% do tempo entre as duas palavras).
const PULO_S: f64 = 0.35;
/// A altura do arco: um tanto fixo mais uma parte da distância.
const ARCO_PX: f32 = 18.0;
const ARCO_POR_DISTANCIA: f32 = 0.15;
/// Achata no fim do pulo (a fração do pulo) e logo depois de pousar.
const ACHATA_NO_FIM: f32 = 0.12;
const ACHATA_DEPOIS_S: f64 = 0.08;
const ACHATADO_MAXIMO: f32 = 0.35;
/// Quanto o anel dura depois de pousar.
const ANEL_S: f64 = 0.35;
/// A pausa mínima entre a última palavra de uma linha e a primeira da seguinte para a bolinha pular de uma à outra.
const PAUSA_MINIMA_S: f64 = 0.25;

/// Uma palavra da linha, onde ela está: o começo dela na música, o centro na horizontal, o topo das letras e a largura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palavra {
    pub t: f64,
    pub x: f32,
    pub y: f32,
    pub largura: f32,
}

/// Onde desenhar a bolinha: o centro, o quanto ela está achatada (0 a 1) e o anel (raio e opacidade), se houver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bolinha {
    pub x: f32,
    pub y: f32,
    pub achatado: f32,
    pub anel: Option<(f32, f32)>,
}

/// O centro da bolinha parada em cima de uma palavra.
fn em_cima(p: &Palavra) -> (f32, f32) {
    (p.x, p.y - RAIO - FOLGA)
}

/// A bolinha no instante `t`, nas palavras da linha cantada; `seguinte` é a primeira palavra da próxima linha (no lugar em
/// que ela vai ficar). `None` antes da primeira palavra começar.
pub fn posicao(palavras: &[Palavra], seguinte: Option<&Palavra>, t: f64, reduzido: bool) -> Option<Bolinha> {
    let i = palavras.iter().rposition(|p| p.t <= t)?;
    let atual = &palavras[i];
    let (x0, y0) = em_cima(atual);
    let parada = Bolinha { x: x0, y: y0, achatado: 0.0, anel: None };
    if reduzido {
        return Some(parada);
    }
    // Para onde ela vai: a próxima palavra da linha, ou a primeira da seguinte, se a pausa der tempo.
    let destino = palavras.get(i + 1).or_else(|| seguinte.filter(|s| s.t - atual.t >= PAUSA_MINIMA_S));
    if let Some(d) = destino {
        let duracao = PULO_S.min(0.6 * (d.t - atual.t)).max(0.0);
        let comeco = d.t - duracao;
        if t >= comeco && duracao > 0.0 {
            let s = ((t - comeco) / duracao).clamp(0.0, 1.0) as f32;
            let (x1, y1) = em_cima(d);
            let arco = ARCO_PX + ARCO_POR_DISTANCIA * (x1 - x0).abs();
            let achatado = if s > 1.0 - ACHATA_NO_FIM { (s - (1.0 - ACHATA_NO_FIM)) / ACHATA_NO_FIM } else { 0.0 };
            return Some(Bolinha {
                x: x0 + (x1 - x0) * s,
                y: y0 + (y1 - y0) * s - arco * 4.0 * s * (1.0 - s),
                achatado: achatado * ACHATADO_MAXIMO,
                anel: None,
            });
        }
    }
    // Parada na palavra. Quem chegou pulando (não a primeira) ainda achata um instante e solta o anel.
    let desde = t - atual.t;
    if i == 0 {
        return Some(parada);
    }
    let achatado =
        if desde < ACHATA_DEPOIS_S { ACHATADO_MAXIMO * (1.0 - (desde / ACHATA_DEPOIS_S) as f32) } else { 0.0 };
    let anel = (desde < ANEL_S).then(|| {
        let p = (desde / ANEL_S) as f32;
        (atual.largura * 0.6 * p, 0.6 * (1.0 - p))
    });
    Some(Bolinha { achatado, anel, ..parada })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    fn p(t: f64, x: f32) -> Palavra {
        Palavra { t, x, y: 100.0, largura: 60.0 }
    }

    const LINHA: [Palavra; 3] = [
        Palavra { t: 1.0, x: 50.0, y: 100.0, largura: 60.0 },
        Palavra { t: 2.0, x: 150.0, y: 100.0, largura: 60.0 },
        Palavra { t: 3.0, x: 250.0, y: 100.0, largura: 60.0 },
    ];

    #[test]
    fn nada_antes_da_primeira() {
        assert_eq!(posicao(&LINHA, None, 0.5, false), None);
    }

    #[test]
    fn espera_na_palavra() {
        let b = posicao(&LINHA, None, 1.3, false).expect("bolinha");
        assert_eq!(b.x, 50.0);
        assert!(b.y < 100.0, "em cima das letras");
        assert_eq!(b.achatado, 0.0);
    }

    #[test]
    fn no_meio_do_pulo_fica_acima() {
        let parada = posicao(&LINHA, None, 1.3, false).expect("bolinha");
        // O pulo para a palavra de 2,0 s dura 0,35 s: o meio é 1,825 s.
        let b = posicao(&LINHA, None, 1.825, false).expect("bolinha");
        assert!(b.x > 50.0 && b.x < 150.0, "entre as duas: {}", b.x);
        assert!(b.y < parada.y - 10.0, "bem acima: {}", b.y);
    }

    #[test]
    fn pousa_na_hora() {
        let b = posicao(&LINHA, None, 2.0, false).expect("bolinha");
        assert!((b.x - 150.0).abs() < 0.01);
    }

    #[test]
    fn anel_depois_de_pousar() {
        let logo = posicao(&LINHA, None, 2.1, false).expect("bolinha");
        let (raio, alfa) = logo.anel.expect("anel");
        assert!(raio > 0.0 && alfa > 0.0);
        assert!(posicao(&LINHA, None, 2.5, false).expect("bolinha").anel.is_none());
        assert!(posicao(&LINHA, None, 1.3, false).expect("bolinha").anel.is_none(), "a primeira palavra não tem anel");
    }

    #[test]
    fn pula_para_a_linha_seguinte_so_com_pausa() {
        let seguinte = p(4.0, 20.0);
        // Pausa de 1 s depois da última palavra (3,0 s): no meio do pulo, entre a última e a da linha seguinte.
        let b = posicao(&LINHA, Some(&seguinte), 3.825, false).expect("bolinha");
        assert!(b.x < 250.0 && b.x > 20.0, "{}", b.x);
        // Pausa de 0,1 s: fica na última.
        let perto = p(3.1, 20.0);
        let b = posicao(&LINHA, Some(&perto), 3.05, false).expect("bolinha");
        assert_eq!(b.x, 250.0);
    }

    #[test]
    fn parada_com_movimento_reduzido() {
        let b = posicao(&LINHA, None, 1.825, true).expect("bolinha");
        assert_eq!(b.x, 50.0);
        assert_eq!(b.achatado, 0.0);
        assert!(posicao(&LINHA, None, 2.1, true).expect("bolinha").anel.is_none());
    }
}
