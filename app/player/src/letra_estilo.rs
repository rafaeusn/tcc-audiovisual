//! Como cada estilo da letra em tela cheia desenha as linhas: a fonte, o peso, o tamanho e o quanto as outras linhas apagam
//! e diminuem com a distância. O GPUI 0.2 não desfoca texto: a distância vira opacidade e tamanho.

use crate::ui::{FONTE, FONTE_TITULO};
use nucleo::EstiloDaLetra;

/// Linhas além disso não aparecem.
const LONGE_DEMAIS: f32 = 5.0;
/// O tamanho para de diminuir a partir desta distância (em linhas).
const ENCOLHE_ATE: f32 = 2.0;

/// A aparência de um estilo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aparencia {
    pub familia: &'static str,
    /// O peso da fonte (400 regular, 700 negrito).
    pub peso: u16,
    /// Quanto do tamanho de base a letra tem.
    pub escala: f32,
    /// Quanto do tamanho a linha perde a cada linha de distância (até [`ENCOLHE_ATE`]).
    pub encolhe: f32,
    /// Quanto de opacidade a linha perde a cada linha de distância.
    pub queda: f32,
    /// A opacidade mínima das linhas ainda à vista.
    pub piso: f32,
    /// Um brilho claro atrás da linha cantada.
    pub brilho: bool,
}

pub fn aparencia(e: EstiloDaLetra) -> Aparencia {
    let a = |familia, peso, escala, encolhe, queda, piso, brilho| Aparencia {
        familia,
        peso,
        escala,
        encolhe,
        queda,
        piso,
        brilho,
    };
    match e {
        EstiloDaLetra::Destaque => a(FONTE, 700, 1.25, 0.08, 0.45, 0.12, false),
        EstiloDaLetra::Brilho => a(FONTE, 600, 1.1, 0.06, 0.4, 0.15, true),
        EstiloDaLetra::Foco => a(FONTE, 700, 1.0, 0.14, 0.3, 0.1, false),
        EstiloDaLetra::Simples => a(FONTE, 600, 0.95, 0.0, 0.22, 0.3, false),
        EstiloDaLetra::Cartaz => a(FONTE_TITULO, 400, 1.45, 0.1, 0.5, 0.1, false),
        EstiloDaLetra::Calma => a(FONTE, 500, 0.8, 0.03, 0.12, 0.45, false),
    }
}

impl Aparencia {
    /// A opacidade da linha a `longe` linhas da cantada (pode ser fracionário, enquanto a letra desliza).
    pub fn alfa(&self, longe: f32) -> f32 {
        let longe = longe.abs();
        if longe >= LONGE_DEMAIS {
            return 0.0;
        }
        (1.0 - self.queda * longe).max(self.piso)
    }

    /// O tamanho da fonte da linha a `longe` linhas da cantada.
    pub fn tamanho(&self, base: f32, longe: f32) -> f32 {
        base * self.escala * (1.0 - self.encolhe * longe.abs().min(ENCOLHE_ATE))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use nucleo::EstiloDaLetra as E;

    #[test]
    fn cada_estilo_tem_a_sua_cara() {
        let todas: Vec<Aparencia> = E::TODOS.iter().map(|&e| aparencia(e)).collect();
        for (i, a) in todas.iter().enumerate() {
            for b in &todas[i + 1..] {
                assert_ne!(a, b, "dois estilos iguais");
            }
            assert_eq!(a.alfa(0.0), 1.0, "a linha cantada é forte");
            assert_eq!(a.alfa(6.0), 0.0, "longe demais some");
        }
        assert_eq!(aparencia(E::Cartaz).familia, crate::ui::FONTE_TITULO);
        let simples = aparencia(E::Simples);
        assert_eq!(simples.tamanho(40.0, 2.0), simples.tamanho(40.0, 0.0), "o Simples não encolhe");
        assert!(aparencia(E::Calma).alfa(3.0) > aparencia(E::Destaque).alfa(3.0));
        assert!(aparencia(E::Foco).tamanho(40.0, 2.0) < aparencia(E::Foco).tamanho(40.0, 0.0));
        assert_eq!(todas.iter().filter(|a| a.brilho).count(), 1);
        assert!(aparencia(E::Brilho).brilho);
    }
}
