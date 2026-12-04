//! Rolar a letra em tela cheia para ler para trás (ou para a frente): ela fica onde a pessoa deixou por alguns segundos e
//! depois volta a seguir a linha cantada.

use std::time::{Duration, Instant};

/// Quanto a letra fica onde a pessoa deixou depois do último rolar.
pub const VOLTA: Duration = Duration::from_secs(4);

/// O quanto a pessoa rolou (em linhas) e quando rolou pela última vez.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rolagem {
    pub deslocamento: f32,
    pub desde: Option<Instant>,
    /// Presa numa linha (escolhendo as linhas do cartão): não segue a música nem volta sozinha.
    pub presa: Option<f32>,
}

impl Rolagem {
    /// Rola `linhas` (negativo: para trás). Soma ao que já estava rolado, se ainda não voltou.
    pub fn rolar(&mut self, linhas: f32, agora: Instant) {
        let base = if self.vale(agora) || self.presa.is_some() { self.deslocamento } else { 0.0 };
        self.deslocamento = base + linhas;
        self.desde = Some(agora);
    }

    /// A linha que a letra mostra no meio: a cantada, ou a que a pessoa rolou até, enquanto ela não volta.
    pub fn alvo(&self, cantada: f32, agora: Instant) -> f32 {
        if let Some(linha) = self.presa {
            return linha + self.deslocamento;
        }
        if self.vale(agora) { cantada + self.deslocamento } else { cantada }
    }

    /// Prende a letra na linha `linha` até [`Self::soltar`].
    // Usado pelo modo de escolher as linhas do cartão (a parte 3 da fase 4, tarefa 3), ainda não ligado.
    #[allow(dead_code)]
    pub fn prender(&mut self, linha: f32) {
        *self = Self { presa: Some(linha), ..Self::default() };
    }

    /// Esquece a rolagem (uma faixa nova).
    pub fn soltar(&mut self) {
        *self = Self::default();
    }

    fn vale(&self, agora: Instant) -> bool {
        self.desde.is_some_and(|d| agora.saturating_duration_since(d) < VOLTA)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn rolar_e_voltar() {
        let agora = Instant::now();
        let mut r = Rolagem::default();
        assert_eq!(r.alvo(10.0, agora), 10.0, "sem rolar, segue a cantada");
        r.rolar(-3.0, agora);
        assert_eq!(r.alvo(10.0, agora + Duration::from_secs(1)), 7.0);
        r.rolar(-1.0, agora + Duration::from_secs(2));
        assert_eq!(r.alvo(10.0, agora + Duration::from_secs(3)), 6.0, "soma e recomeça a espera");
        assert_eq!(r.alvo(10.0, agora + Duration::from_secs(7)), 10.0, "4 s depois do último rolar, volta");
        r.rolar(-2.0, agora + Duration::from_secs(8));
        r.soltar();
        assert_eq!(r.alvo(10.0, agora + Duration::from_secs(8)), 10.0, "faixa nova volta na hora");
    }

    #[test]
    fn presa_durante_a_escolha() {
        let agora = Instant::now();
        let mut r = Rolagem::default();
        r.prender(5.0);
        assert_eq!(r.alvo(10.0, agora + Duration::from_secs(30)), 5.0, "presa, não segue a música nem volta");
        r.rolar(-2.0, agora);
        assert_eq!(r.alvo(10.0, agora + Duration::from_secs(30)), 3.0, "a rodinha ainda rola");
        r.soltar();
        assert_eq!(r.alvo(10.0, agora), 10.0);
    }
}
