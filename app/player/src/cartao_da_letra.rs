//! Escolher as linhas da letra para o cartão de compartilhar (até 12), e o nome do arquivo. Só a lógica.

// A tela que usa isto (a parte 3 da fase 4, tarefa 3) ainda não está ligada.
#![allow(dead_code)]

use std::collections::BTreeSet;

/// Quantas linhas cabem num cartão.
pub const MAXIMO_DE_LINHAS: usize = 12;
/// O nome do arquivo não passa disso (o Windows aceita caminhos curtos com folga).
const MAXIMO_DO_NOME: usize = 110;

/// As linhas escolhidas da letra da música `chave`, e o formato do cartão.
#[derive(Clone, Debug, PartialEq)]
pub struct Escolha {
    pub chave: String,
    pub linhas: BTreeSet<usize>,
    pub formato: cartao::Formato,
}

impl Escolha {
    pub fn nova(chave: String) -> Self {
        Self { chave, linhas: BTreeSet::new(), formato: cartao::Formato::Quadrado }
    }

    /// Marca ou desmarca a linha `i`. Devolve se mudou (a 13ª não entra).
    pub fn alternar(&mut self, i: usize) -> bool {
        if self.linhas.remove(&i) {
            return true;
        }
        if self.linhas.len() >= MAXIMO_DE_LINHAS {
            return false;
        }
        self.linhas.insert(i)
    }

    /// O texto das linhas escolhidas, na ordem da letra, sem as vazias.
    pub fn textos(&self, linhas: &[letras::Linha]) -> Vec<String> {
        self.linhas
            .iter()
            .filter_map(|&i| linhas.get(i))
            .map(|l| l.texto.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect()
    }
}

/// "Artista - Título (letra).png", sem os caracteres que o Windows não aceita num nome de arquivo.
pub fn nome_do_arquivo(titulo: &str, artista: &str) -> String {
    let limpo = |t: &str| {
        let t: String = t.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { ' ' } else { c }).collect();
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let (titulo, artista) = (limpo(titulo), limpo(artista));
    let base = if artista.is_empty() { titulo } else { format!("{artista} - {titulo}") };
    let base: String = base.chars().take(MAXIMO_DO_NOME).collect();
    format!("{} (letra).png", base.trim_end())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linha(texto: &str) -> letras::Linha {
        letras::Linha { t: 0.0, texto: texto.into(), palavras: Vec::new() }
    }

    #[test]
    fn escolhe_ate_doze() {
        let mut e = Escolha::nova("m".into());
        for i in 0..12 {
            assert!(e.alternar(i));
        }
        assert!(!e.alternar(12), "a 13ª não entra");
        assert!(e.alternar(3), "tirar uma");
        assert!(e.alternar(12), "e outra entra no lugar");
        assert_eq!(e.linhas.len(), 12);
    }

    #[test]
    fn textos_na_ordem() {
        let linhas = [linha("zero"), linha("um"), linha(""), linha("três"), linha("quatro"), linha("cinco")];
        let mut e = Escolha::nova("m".into());
        for i in [5, 1, 3, 2] {
            e.alternar(i);
        }
        assert_eq!(e.textos(&linhas), vec!["um", "três", "cinco"], "na ordem da letra, sem a vazia");
    }

    #[test]
    fn nome_sem_caracteres_proibidos() {
        assert_eq!(nome_do_arquivo("a/b:c?", "Banda"), "Banda - a b c (letra).png");
        assert_eq!(nome_do_arquivo("Música", ""), "Música (letra).png");
        assert!(nome_do_arquivo(&"x".repeat(300), "y").chars().count() <= 130);
    }
}
