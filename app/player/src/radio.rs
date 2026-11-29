//! O rádio (fase 3, parte 2): tocar sem fim músicas parecidas com uma faixa ou um artista. O provedor manda as
//! parecidas (`radio`); quando a fila está acabando, o Player pede o rádio da última faixa e acrescenta só as que ainda
//! não vieram. Aqui só a lógica, testada; o `Player` a usa em `app/radio.rs`.

use provedores::Faixa;
use std::collections::HashSet;
use std::time::Instant;

/// Faltando menos que isto depois da de agora, o rádio pede mais.
pub const FALTANDO: usize = 3;

/// O estado do rádio no Player.
#[derive(Debug, Default)]
pub struct Radio {
    /// A faixa que começa o rádio (toca primeiro), enquanto as parecidas não chegam.
    pub semente: Option<Faixa>,
    /// O rádio está tocando.
    pub ligado: bool,
    /// As faixas que já vieram (pela chave `servico:id`), para não repetir.
    pub vistos: HashSet<String>,
    /// O pedido de mais, a caminho (a faixa de onde ele saiu e desde quando).
    pub pedido: Option<(Faixa, Instant)>,
    /// Depois de uma falha, só pede de novo a partir daqui.
    pub espera_ate: Option<Instant>,
}

impl Radio {
    /// Liga o rádio com a lista que começou a tocar.
    pub fn ligar(&mut self, lista: &[Faixa]) {
        *self = Self { ligado: true, vistos: lista.iter().map(Faixa::chave).collect(), ..Self::default() };
    }

    pub fn desligar(&mut self) {
        *self = Self::default();
    }
}

/// A lista que começa o rádio: a semente (se é uma faixa) e as parecidas, sem repetir.
pub fn lista_inicial(semente: Option<&Faixa>, parecidas: &[Faixa]) -> Vec<Faixa> {
    let mut vistos = HashSet::new();
    semente.into_iter().chain(parecidas).filter(|f| vistos.insert(f.chave())).cloned().collect()
}

/// As parecidas que ainda não vieram (e as marca como vistas).
pub fn novas(parecidas: &[Faixa], vistos: &mut HashSet<String>) -> Vec<Faixa> {
    parecidas.iter().filter(|f| vistos.insert(f.chave())).cloned().collect()
}

/// A fila está acabando: faltam menos de [`FALTANDO`] depois da de agora.
pub fn precisa_de_mais(total: usize, atual: Option<usize>) -> bool {
    let depois = atual.map_or(total, |a| total.saturating_sub(a + 1));
    depois < FALTANDO
}

#[cfg(test)]
mod testes {
    use super::*;

    fn f(id: &str) -> Faixa {
        Faixa { servico: "yt".into(), id: id.into(), titulo: id.into(), ..Faixa::default() }
    }

    #[test]
    fn a_semente_toca_primeiro_e_nada_repete() {
        let lista = lista_inicial(Some(&f("a")), &[f("b"), f("a"), f("c"), f("b")]);
        assert_eq!(lista.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        let sem_semente = lista_inicial(None, &[f("b"), f("c")]);
        assert_eq!(sem_semente.len(), 2, "o rádio de um artista começa pelas parecidas");
    }

    #[test]
    fn mais_do_radio_so_traz_as_que_nao_vieram() {
        let mut r = Radio::default();
        r.ligar(&[f("a"), f("b")]);
        assert!(r.ligado);
        let vieram = novas(&[f("b"), f("c"), f("d"), f("c")], &mut r.vistos);
        assert_eq!(vieram.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["c", "d"]);
        assert!(novas(&[f("a"), f("d")], &mut r.vistos).is_empty(), "tudo repetido: nada novo");
        r.desligar();
        assert!(!r.ligado && r.vistos.is_empty());
    }

    #[test]
    fn pede_mais_quando_a_fila_acaba() {
        assert!(!precisa_de_mais(10, Some(0)));
        assert!(!precisa_de_mais(10, Some(6)), "faltam 3");
        assert!(precisa_de_mais(10, Some(7)), "faltam 2");
        assert!(precisa_de_mais(10, Some(9)), "é a última");
        assert!(precisa_de_mais(2, None));
    }
}
