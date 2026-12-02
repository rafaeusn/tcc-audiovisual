//! Os significados do Genius na página Letra da faixa: em que linhas da letra cada trecho anotado está.

use letras::{Linha, Significado, normalizar};

/// Um pedaço de trecho mais curto que isso só casa quando a linha inteira está nele (senão "oh" casaria com tudo).
const PEDACO_MINIMO: usize = 12;

/// Para cada significado, as linhas da letra em que o trecho dele está (comparando sem maiúsculas nem acentos). Um
/// trecho de várias linhas casa com cada uma delas.
pub fn anotar(linhas: &[Linha], significados: &[Significado]) -> Vec<Vec<usize>> {
    let normais: Vec<String> = linhas.iter().map(|l| normalizar(&l.texto)).collect();
    significados
        .iter()
        .map(|s| {
            let pedacos: Vec<String> = s.trecho.lines().map(normalizar).filter(|p| !p.is_empty()).collect();
            normais
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    !l.is_empty()
                        && pedacos.iter().any(|p| {
                            l.contains(p.as_str()) || (p.contains(l.as_str()) && l.chars().count() >= PEDACO_MINIMO)
                        })
                })
                .map(|(i, _)| i)
                .collect()
        })
        .collect()
}

/// A ordem de mostrar os significados: pela primeira linha que cada um anota; os que não casam com nenhuma, no fim.
pub fn em_ordem(anotados: &[Vec<usize>]) -> Vec<usize> {
    let mut ordem: Vec<usize> = (0..anotados.len()).collect();
    ordem.sort_by_key(|&i| anotados[i].first().copied().unwrap_or(usize::MAX));
    ordem
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linha(texto: &str) -> Linha {
        Linha { t: 0.0, texto: texto.into(), palavras: Vec::new() }
    }

    #[test]
    fn anotar_casa_os_trechos() {
        let linhas = [
            linha("Primeira linha inventada"),
            linha("Segunda LINHA inventada"),
            linha("terceira"),
            linha("ação final do teste"),
        ];
        let s = [
            Significado { trecho: "primeira linha inventada\nsegunda linha inventada".into(), texto: "a".into() },
            Significado { trecho: "algo que não está na letra".into(), texto: "b".into() },
            Significado { trecho: "Acao final do teste".into(), texto: "c".into() },
        ];
        assert_eq!(anotar(&linhas, &s), vec![vec![0, 1], vec![], vec![3]]);
        // Na ordem da letra; os que não casam, no fim.
        assert_eq!(em_ordem(&anotar(&linhas, &s)), vec![0, 2, 1]);
    }
}
