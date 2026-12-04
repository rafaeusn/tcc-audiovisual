//! Escolher as linhas da letra para o cartão de compartilhar (até 12), o nome do arquivo e a capa. Só a lógica.

use std::collections::BTreeSet;
use std::path::PathBuf;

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

/// O que fazer com o cartão pronto.
#[derive(Clone, Debug, PartialEq)]
pub enum AcaoDoCartao {
    Copiar,
    Salvar(PathBuf),
}

/// A capa da música (BGRA, como o Windows a entrega) em RGBA e quadrada, para o cartão. A de um vídeo fica com o quadrado
/// do meio.
pub fn capa_do_cartao(capa: &sessao::Capa) -> Option<cartao::Capa> {
    let (l, a) = (capa.largura as usize, capa.altura as usize);
    if l == 0 || a == 0 || capa.bgra.len() < l * a * 4 {
        return None;
    }
    let (x, y, lado) = crate::capas::recorte_quadrado(capa.largura, capa.altura)
        .map_or((0, 0, (l, a)), |(x, y, lado)| (x as usize, y as usize, (lado as usize, lado as usize)));
    let mut rgba = Vec::with_capacity(lado.0 * lado.1 * 4);
    for linha in y..y + lado.1 {
        let comeco = (linha * l + x) * 4;
        for p in capa.bgra[comeco..comeco + lado.0 * 4].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    Some(cartao::Capa { largura: lado.0 as u32, altura: lado.1 as u32, rgba })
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
#[allow(clippy::expect_used)]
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
    fn capa_em_rgba_e_quadrada() {
        // 4 × 2: à esquerda azul, à direita vermelho (em BGRA); o quadrado do meio pega as colunas 1 e 2.
        let azul = [255, 0, 0, 255];
        let vermelho = [0, 0, 255, 255];
        let bgra: Vec<u8> = (0..2).flat_map(|_| [azul, azul, vermelho, vermelho]).flatten().collect();
        let capa = capa_do_cartao(&sessao::Capa { largura: 4, altura: 2, bgra }).expect("capa");
        assert_eq!((capa.largura, capa.altura), (2, 2));
        assert_eq!(&capa.rgba[..4], &[0, 0, 255, 255], "azul em RGBA");
        assert_eq!(&capa.rgba[4..8], &[255, 0, 0, 255], "vermelho em RGBA");
        assert!(capa_do_cartao(&sessao::Capa { largura: 4, altura: 4, bgra: vec![0; 8] }).is_none(), "curta demais");
    }

    #[test]
    fn nome_sem_caracteres_proibidos() {
        assert_eq!(nome_do_arquivo("a/b:c?", "Banda"), "Banda - a b c (letra).png");
        assert_eq!(nome_do_arquivo("Música", ""), "Música (letra).png");
        assert!(nome_do_arquivo(&"x".repeat(300), "y").chars().count() <= 130);
    }
}
