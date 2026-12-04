//! O editor de sincronia da letra: arrumar o texto (ou colar uma letra) e marcar o tempo de cada linha (ou de cada
//! palavra) no ritmo da música. Só a lógica; a tela é `ui/editor_da_letra.rs`.

use std::ops::Range;

/// Uma linha no editor: o tempo dela (se já tem) e o de cada palavra (separadas por espaço; vazio = sem tempos de
/// palavra).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinhaEditada {
    pub t: Option<f64>,
    pub texto: String,
    pub palavras: Vec<Option<f64>>,
}

impl LinhaEditada {
    fn de_texto(texto: &str) -> Self {
        Self { t: None, texto: texto.trim().to_string(), palavras: Vec::new() }
    }

    /// Onde cada palavra começa, em letras (não em bytes).
    fn comecos_das_palavras(&self) -> Vec<usize> {
        let mut comecos = Vec::new();
        let mut antes_espaco = true;
        for (i, c) in self.texto.chars().enumerate() {
            if !c.is_whitespace() && antes_espaco {
                comecos.push(i);
            }
            antes_espaco = c.is_whitespace();
        }
        comecos
    }

    /// O texto mudou: os tempos das palavras não valem mais.
    fn mudou_o_texto(&mut self) {
        self.palavras.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    /// Arrumar o texto.
    Texto,
    /// Marcar os tempos no ritmo da música.
    Ritmo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direcao {
    Esquerda,
    Direita,
    Cima,
    Baixo,
    Inicio,
    Fim,
}

/// Uma marca feita no ritmo, para desfazer: a linha como estava e onde o editor estava.
#[derive(Clone, Debug, PartialEq)]
struct Marca {
    atual: usize,
    palavra: usize,
    antes: LinhaEditada,
}

/// O editor da letra da música `chave`.
#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    pub chave: String,
    pub linhas: Vec<LinhaEditada>,
    /// A linha em que a pessoa está (o cursor no texto; a próxima a marcar no ritmo).
    pub atual: usize,
    /// O cursor na linha atual, em bytes.
    pub cursor: usize,
    /// O trecho ainda em composição (a tecla morta), em bytes na linha atual.
    pub marcado: Option<Range<usize>>,
    pub modo: Modo,
    /// Marcar palavra por palavra (senão, linha por linha).
    pub por_palavra: bool,
    /// Quanto a pessoa costuma tocar atrasada: sai de cada marca.
    pub atraso_do_toque: f64,
    /// Algo mudou desde que abriu (para perguntar antes de descartar).
    pub mudou: bool,
    /// A próxima palavra a marcar na linha atual.
    palavra: usize,
    marcas: Vec<Marca>,
}

impl Editor {
    /// Abre a letra que está na tela. `sincronizada` falso: os tempos dela não valem (todos em zero).
    pub fn da_letra(chave: String, linhas: &[letras::Linha], sincronizada: bool) -> Self {
        let mut editadas: Vec<LinhaEditada> = linhas
            .iter()
            .map(|l| {
                let mut e =
                    LinhaEditada { t: sincronizada.then_some(l.t), texto: l.texto.clone(), palavras: Vec::new() };
                if sincronizada && !l.palavras.is_empty() {
                    let palavras: Vec<Option<f64>> = e
                        .comecos_das_palavras()
                        .into_iter()
                        .map(|c| l.palavras.iter().find(|p| p.letra == c).map(|p| p.t))
                        .collect();
                    if palavras.iter().any(Option::is_some) {
                        e.palavras = palavras;
                    }
                }
                e
            })
            .collect();
        if editadas.is_empty() {
            editadas.push(LinhaEditada::default());
        }
        let por_palavra = editadas.iter().any(|l| !l.palavras.is_empty());
        Self {
            chave,
            linhas: editadas,
            atual: 0,
            cursor: 0,
            marcado: None,
            modo: Modo::Texto,
            por_palavra,
            atraso_do_toque: 0.0,
            mudou: false,
            palavra: 0,
            marcas: Vec::new(),
        }
    }

    /// Troca a letra inteira pelo texto colado: um LRC com tempos é lido com eles; texto puro vira linhas sem tempo.
    pub fn colar(&mut self, texto: &str) {
        let lrc = letras::ler_lrc(texto);
        let novo = if lrc.is_empty() {
            let mut e = Self::da_letra(self.chave.clone(), &[], false);
            e.linhas = texto.trim().lines().map(LinhaEditada::de_texto).collect();
            if e.linhas.is_empty() {
                e.linhas.push(LinhaEditada::default());
            }
            e
        } else {
            Self::da_letra(self.chave.clone(), &lrc, true)
        };
        *self = Self { modo: self.modo, atraso_do_toque: self.atraso_do_toque, mudou: true, ..novo };
    }

    fn linha(&mut self) -> &mut LinhaEditada {
        let i = self.atual.min(self.linhas.len().saturating_sub(1));
        &mut self.linhas[i]
    }

    // ------------------------------------------------------------------ texto

    /// Escreve no cursor (ou no lugar do trecho em composição). `marcar`: o escrito ainda está em composição (a tecla
    /// morta). Uma quebra de linha no meio vira linha nova.
    pub fn escrever(&mut self, novo: &str, marcar: bool) {
        let mut partes = novo.split('\n');
        let primeira: String = partes.next().unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
        let len = self.linha().texto.len();
        let faixa = self
            .marcado
            .take()
            .filter(|r| r.start <= r.end && r.end <= len)
            .unwrap_or(self.cursor.min(len)..self.cursor.min(len));
        let comeco = faixa.start;
        let linha = self.linha();
        linha.texto.replace_range(faixa, &primeira);
        linha.mudou_o_texto();
        self.cursor = comeco + primeira.len();
        if marcar && !primeira.is_empty() {
            self.marcado = Some(comeco..self.cursor);
        }
        for parte in partes {
            self.quebrar();
            let parte: String = parte.chars().filter(|c| !c.is_control()).collect();
            let linha = self.linha();
            linha.texto.insert_str(0, &parte);
            self.cursor = parte.len();
        }
        self.mudou = true;
    }

    /// Backspace: apaga a letra antes do cursor; no começo da linha, junta com a de cima.
    pub fn apagar(&mut self) {
        if let Some(r) = self.marcado.take() {
            self.cursor = r.start;
            let linha = self.linha();
            if r.end <= linha.texto.len() {
                linha.texto.replace_range(r, "");
                linha.mudou_o_texto();
            }
        } else if self.cursor > 0 {
            let cursor = self.cursor;
            let linha = self.linha();
            let antes = linha.texto[..cursor].char_indices().next_back().map_or(0, |(i, _)| i);
            linha.texto.replace_range(antes..cursor, "");
            linha.mudou_o_texto();
            self.cursor = antes;
        } else if self.atual > 0 {
            let de_baixo = self.linhas.remove(self.atual);
            self.atual -= 1;
            let linha = self.linha();
            let cursor = linha.texto.len();
            linha.texto.push_str(&de_baixo.texto);
            if !de_baixo.texto.is_empty() {
                linha.mudou_o_texto();
            }
            self.cursor = cursor;
        } else {
            return;
        }
        self.mudou = true;
    }

    /// Delete: apaga a letra depois do cursor; no fim da linha, junta com a de baixo.
    pub fn apagar_a_frente(&mut self) {
        self.marcado = None;
        let cursor = self.cursor;
        let linha = self.linha();
        if let Some(c) = linha.texto[cursor.min(linha.texto.len())..].chars().next() {
            linha.texto.replace_range(cursor..cursor + c.len_utf8(), "");
            linha.mudou_o_texto();
        } else if self.atual + 1 < self.linhas.len() {
            let de_baixo = self.linhas.remove(self.atual + 1);
            let linha = self.linha();
            linha.texto.push_str(&de_baixo.texto);
            if !de_baixo.texto.is_empty() {
                linha.mudou_o_texto();
            }
        } else {
            return;
        }
        self.mudou = true;
    }

    /// Enter: o resto da linha vai para uma linha nova, sem tempo.
    pub fn quebrar(&mut self) {
        self.marcado = None;
        let cursor = self.cursor;
        let linha = self.linha();
        let cursor = cursor.min(linha.texto.len());
        let resto = linha.texto.split_off(cursor);
        if !resto.is_empty() {
            linha.mudou_o_texto();
        }
        let i = self.atual.min(self.linhas.len() - 1) + 1;
        self.linhas.insert(i, LinhaEditada { t: None, texto: resto, palavras: Vec::new() });
        self.atual = i;
        self.cursor = 0;
        self.mudou = true;
    }

    /// Anda com o cursor.
    pub fn mover(&mut self, direcao: Direcao) {
        self.marcado = None;
        let cursor = self.cursor;
        let texto = self.linha().texto.clone();
        let cursor = cursor.min(texto.len());
        match direcao {
            Direcao::Esquerda => {
                if let Some((i, _)) = texto[..cursor].char_indices().next_back() {
                    self.cursor = i;
                } else if self.atual > 0 {
                    self.atual -= 1;
                    self.cursor = self.linha().texto.len();
                }
            }
            Direcao::Direita => {
                if let Some(c) = texto[cursor..].chars().next() {
                    self.cursor = cursor + c.len_utf8();
                } else if self.atual + 1 < self.linhas.len() {
                    self.atual += 1;
                    self.cursor = 0;
                }
            }
            Direcao::Cima | Direcao::Baixo => {
                let coluna = texto[..cursor].chars().count();
                let destino = if direcao == Direcao::Cima {
                    self.atual.checked_sub(1)
                } else {
                    Some(self.atual + 1).filter(|&i| i < self.linhas.len())
                };
                if let Some(i) = destino {
                    self.atual = i;
                    let texto = &self.linhas[i].texto;
                    self.cursor = texto.char_indices().nth(coluna).map_or(texto.len(), |(b, _)| b);
                }
            }
            Direcao::Inicio => self.cursor = 0,
            Direcao::Fim => self.cursor = texto.len(),
        }
    }

    /// Vai para a linha `i` (um clique nela), com o cursor no fim; no ritmo, ela é a próxima a marcar.
    pub fn ir_para_linha(&mut self, i: usize) {
        self.marcado = None;
        self.atual = i.min(self.linhas.len() - 1);
        self.cursor = self.linhas[self.atual].texto.len();
        self.palavra = 0;
    }

    // ------------------------------------------------------------------ ritmo

    /// A palavra que a próxima marca vai marcar (no modo por palavra).
    pub fn proxima_palavra(&self) -> usize {
        self.palavra
    }

    /// Marca o instante `agora` (segundos da música) na linha atual (ou na palavra seguinte dela) e anda.
    pub fn marcar(&mut self, agora: f64) {
        let t = (agora - self.atraso_do_toque).max(0.0);
        let atual = self.atual.min(self.linhas.len() - 1);
        self.marcas.push(Marca { atual, palavra: self.palavra, antes: self.linhas[atual].clone() });
        let por_palavra = self.por_palavra;
        let palavra = self.palavra;
        let linha = &mut self.linhas[atual];
        let n = linha.comecos_das_palavras().len();
        if !por_palavra || n == 0 {
            linha.t = Some(t);
            linha.palavras.clear();
            self.passar_de_linha();
        } else {
            linha.palavras.resize(n, None);
            if palavra == 0 {
                linha.t = Some(t);
            }
            linha.palavras[palavra.min(n - 1)] = Some(t);
            if palavra + 1 >= n {
                self.passar_de_linha();
            } else {
                self.palavra = palavra + 1;
            }
        }
        self.mudou = true;
    }

    fn passar_de_linha(&mut self) {
        self.palavra = 0;
        if self.atual + 1 < self.linhas.len() {
            self.atual += 1;
        }
        self.cursor = 0;
    }

    /// Desfaz a última marca.
    pub fn desfazer(&mut self) {
        if let Some(m) = self.marcas.pop()
            && m.atual < self.linhas.len()
        {
            self.linhas[m.atual] = m.antes;
            self.atual = m.atual;
            self.palavra = m.palavra;
            self.mudou = true;
        }
    }

    /// Pula a linha atual sem marcar.
    pub fn aceitar(&mut self) {
        self.passar_de_linha();
    }

    /// Move a linha atual (e as palavras dela) `s` segundos.
    pub fn deslocar(&mut self, s: f64) {
        let linha = self.linha();
        let Some(t) = linha.t else { return };
        linha.t = Some((t + s).max(0.0));
        for p in linha.palavras.iter_mut().flatten() {
            *p = (*p + s).max(0.0);
        }
        self.mudou = true;
    }

    /// O trecho para ouvir a linha atual de novo: de 1 s antes dela até o começo da seguinte (os dois conhecidos).
    pub fn laco(&self) -> Option<(f64, f64)> {
        let comeco = self.linhas.get(self.atual)?.t?;
        let fim = self.linhas.get(self.atual + 1)?.t?;
        (fim > comeco).then_some(((comeco - 1.0).max(0.0), fim))
    }

    // ------------------------------------------------------------------ resultado

    /// Alguma linha tem tempo.
    pub fn sincronizada(&self) -> bool {
        self.linhas.iter().any(|l| l.t.is_some())
    }

    /// A letra pronta. Sem nenhum tempo, é uma letra de texto (tudo em zero); com tempos, toda linha com texto precisa
    /// do dela e eles não podem voltar. As linhas vazias sem tempo (entre as estrofes) saem.
    pub fn resultado(&self) -> Result<Vec<letras::Linha>, String> {
        if !self.sincronizada() {
            let linhas: Vec<letras::Linha> = self
                .linhas
                .iter()
                .map(|l| letras::Linha { t: 0.0, texto: l.texto.trim().to_string(), palavras: Vec::new() })
                .collect();
            return if linhas.iter().all(|l| l.texto.is_empty()) {
                Err("A letra está vazia".into())
            } else {
                Ok(linhas)
            };
        }
        let faltam: Vec<usize> = (0..self.linhas.len())
            .filter(|&i| self.linhas[i].t.is_none() && !self.linhas[i].texto.trim().is_empty())
            .map(|i| i + 1)
            .collect();
        if !faltam.is_empty() {
            return Err(aviso_de_falta(&faltam));
        }
        let mut saida = Vec::new();
        let mut anterior: Option<(usize, f64)> = None;
        for (i, l) in self.linhas.iter().enumerate() {
            let Some(t) = l.t else { continue };
            if let Some((j, ta)) = anterior
                && t < ta
            {
                return Err(format!("A linha {} começa antes da {}", i + 1, j + 1));
            }
            anterior = Some((i, t));
            let palavras = l
                .comecos_das_palavras()
                .into_iter()
                .zip(&l.palavras)
                .filter_map(|(letra, t)| t.map(|t| letras::Palavra { t, letra }))
                .collect();
            saida.push(letras::Linha { t, texto: l.texto.trim_end().to_string(), palavras });
        }
        Ok(saida)
    }

    /// A letra em LRC, para guardar (e para o LRCLIB, sem as palavras).
    pub fn lrc(&self) -> Result<String, String> {
        Ok(letras::escrever_lrc(&self.resultado()?, true))
    }
}

/// "Falta o tempo da linha 3", "Faltam os tempos das linhas 3 e 7", "... das linhas 2, 4 e 9", ou, com muitas,
/// "Faltam os tempos de 14 linhas, a partir da 3".
fn aviso_de_falta(linhas: &[usize]) -> String {
    match linhas {
        [] => String::new(),
        [uma] => format!("Falta o tempo da linha {uma}"),
        _ if linhas.len() > 5 => format!("Faltam os tempos de {} linhas, a partir da {}", linhas.len(), linhas[0]),
        [antes @ .., ultima] => {
            let antes: Vec<String> = antes.iter().map(usize::to_string).collect();
            format!("Faltam os tempos das linhas {} e {ultima}", antes.join(", "))
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    fn editor(lrc: &str) -> Editor {
        Editor::da_letra("m".into(), &letras::ler_lrc(lrc), true)
    }

    fn textos(e: &Editor) -> Vec<&str> {
        e.linhas.iter().map(|l| l.texto.as_str()).collect()
    }

    #[test]
    fn abre_a_letra_e_volta_igual() {
        let lrc = "[00:05.00]<00:05.00>primeira <00:05.80>linha\n[00:12.34]sem marcas\n[01:02.50]três\n";
        let e = editor(lrc);
        assert!(e.por_palavra, "a letra tinha palavras");
        assert_eq!(e.linhas[0].palavras, vec![Some(5.0), Some(5.8)]);
        assert_eq!(e.lrc().expect("lrc"), lrc);
        let vazio = Editor::da_letra("m".into(), &[], false);
        assert_eq!(vazio.linhas, vec![LinhaEditada::default()], "sem letra, uma linha para escrever");
        let texto = Editor::da_letra("m".into(), &letras::ler_lrc("[00:00.00]um\n[00:00.00]dois"), false);
        assert!(!texto.sincronizada(), "letra de texto abre sem tempos");
    }

    #[test]
    fn colar_texto_e_lrc() {
        let mut e = Editor::da_letra("m".into(), &[], false);
        e.colar("  linha um\r\n\nlinha  três  \n");
        assert_eq!(textos(&e), vec!["linha um", "", "linha  três"]);
        assert!(!e.sincronizada() && e.mudou);
        e.colar("[00:01.00]um\n[00:02.50]dois");
        assert_eq!(textos(&e), vec!["um", "dois"]);
        assert_eq!(e.linhas[1].t, Some(2.5));
    }

    #[test]
    fn escrever_no_meio_e_tecla_morta() {
        let mut e = Editor::da_letra("m".into(), &[], false);
        e.escrever("cxo", false);
        e.mover(Direcao::Esquerda);
        e.apagar();
        assert_eq!((e.linhas[0].texto.as_str(), e.cursor), ("co", 1));
        e.escrever("~", true);
        assert_eq!(e.marcado, Some(1..2));
        e.escrever("ã", false);
        assert_eq!(e.linhas[0].texto, "cão", "a tecla morta vira a letra com acento");
        assert_eq!(e.marcado, None);
        e.mover(Direcao::Fim);
        e.escrever(" e\nmais", false);
        assert_eq!(textos(&e), vec!["cão e", "mais"], "a quebra colada vira linha");
    }

    #[test]
    fn quebrar_e_juntar() {
        let mut e = editor("[00:01.00]primeira linha\n[00:03.00]segunda");
        e.ir_para_linha(0);
        e.mover(Direcao::Inicio);
        for _ in 0.."primeira".len() {
            e.mover(Direcao::Direita);
        }
        e.quebrar();
        assert_eq!(textos(&e), vec!["primeira", " linha", "segunda"]);
        assert_eq!((e.atual, e.cursor, e.linhas[1].t), (1, 0, None), "a nova fica sem tempo");
        e.apagar();
        assert_eq!(textos(&e), vec!["primeira linha", "segunda"], "Backspace no começo junta");
        assert_eq!((e.atual, e.linhas[0].t), (0, Some(1.0)));
        e.mover(Direcao::Fim);
        e.apagar_a_frente();
        assert_eq!(textos(&e), vec!["primeira linhasegunda"], "Delete no fim junta a de baixo");
    }

    #[test]
    fn editar_tira_os_tempos_das_palavras() {
        let mut e = editor("[00:05.00]<00:05.00>primeira <00:05.80>linha\n[00:09.00]<00:09.00>outra");
        e.ir_para_linha(0);
        e.escrever("s", false);
        assert!(e.linhas[0].palavras.is_empty(), "o texto mudou");
        assert_eq!(e.linhas[0].t, Some(5.0), "o tempo da linha fica");
        assert_eq!(e.linhas[1].palavras, vec![Some(9.0)], "a outra linha não muda");
    }

    #[test]
    fn marcar_por_linha_com_atraso_do_toque() {
        let mut e = Editor::da_letra("m".into(), &[], false);
        e.colar("um\ndois\ntrês");
        e.modo = Modo::Ritmo;
        e.atraso_do_toque = 0.2;
        e.marcar(1.2);
        e.marcar(3.0);
        assert_eq!((e.linhas[0].t, e.linhas[1].t, e.atual), (Some(1.0), Some(2.8), 2));
        e.marcar(0.1);
        assert_eq!(e.linhas[2].t, Some(0.0), "nunca antes do zero");
        assert_eq!(e.atual, 2, "a última fica");
    }

    #[test]
    fn marcar_por_palavra_passa_de_linha() {
        let mut e = Editor::da_letra("m".into(), &[], false);
        e.colar("uma linha aqui\noutra");
        e.por_palavra = true;
        e.marcar(1.0);
        assert_eq!((e.linhas[0].t, e.atual, e.proxima_palavra()), (Some(1.0), 0, 1));
        e.marcar(1.5);
        e.marcar(2.0);
        assert_eq!(e.linhas[0].palavras, vec![Some(1.0), Some(1.5), Some(2.0)]);
        assert_eq!((e.atual, e.proxima_palavra()), (1, 0), "a última palavra passa de linha");
        let pronta = e.resultado().expect_err("falta a segunda");
        assert_eq!(pronta, "Falta o tempo da linha 2");
        e.marcar(3.0);
        let linhas = e.resultado().expect("pronta");
        assert_eq!(linhas[0].palavras.iter().map(|p| p.letra).collect::<Vec<_>>(), vec![0, 4, 10]);
    }

    #[test]
    fn desfazer_e_deslocar() {
        let mut e = Editor::da_letra("m".into(), &[], false);
        e.colar("um\ndois");
        e.marcar(1.0);
        e.marcar(2.0);
        e.desfazer();
        assert_eq!((e.linhas[1].t, e.atual), (None, 1));
        e.desfazer();
        assert_eq!((e.linhas[0].t, e.atual), (None, 0));
        e.desfazer();
        e.marcar(1.0);
        e.ir_para_linha(0);
        e.deslocar(-0.25);
        assert_eq!(e.linhas[0].t, Some(0.75));
        e.deslocar(-5.0);
        assert_eq!(e.linhas[0].t, Some(0.0));
    }

    #[test]
    fn laco_da_linha() {
        let mut e = editor("[00:10.00]um\n[00:14.00]dois\n[00:20.00]três");
        e.ir_para_linha(1);
        assert_eq!(e.laco(), Some((13.0, 20.0)));
        e.ir_para_linha(2);
        assert_eq!(e.laco(), None, "a última não tem fim conhecido");
        e.ir_para_linha(0);
        e.linhas[1].t = None;
        assert_eq!(e.laco(), None);
    }

    #[test]
    fn resultado_avisa_falta_e_ordem() {
        let mut e = editor("[00:01.00]um\n[00:02.00]dois\n[00:03.00]três\n[00:04.00]quatro\n[00:05.00]cinco");
        e.linhas[1].t = None;
        e.linhas[3].t = None;
        assert_eq!(e.resultado().expect_err("faltam"), "Faltam os tempos das linhas 2 e 4");
        e.linhas[1].t = Some(2.0);
        e.linhas[3].t = Some(2.5);
        assert_eq!(e.resultado().expect_err("volta"), "A linha 4 começa antes da 3");
        e.linhas[3].t = Some(4.0);
        e.linhas.insert(2, LinhaEditada::default());
        assert_eq!(e.resultado().expect("pronta").len(), 5, "a linha vazia sem tempo sai");
        assert_eq!(aviso_de_falta(&[2, 4, 9]), "Faltam os tempos das linhas 2, 4 e 9");
        assert_eq!(aviso_de_falta(&[3, 4, 5, 6, 7, 8]), "Faltam os tempos de 6 linhas, a partir da 3");
    }

    #[test]
    fn sem_tempos_vira_texto() {
        let mut e = Editor::da_letra("m".into(), &[], false);
        e.colar("um\n\ndois");
        let linhas = e.resultado().expect("texto");
        assert!(linhas.iter().all(|l| l.t == 0.0));
        assert_eq!(e.lrc().expect("lrc"), "[00:00.00]um\n[00:00.00]\n[00:00.00]dois\n");
        assert_eq!(letras::ler_lrc(&e.lrc().expect("lrc")).len(), 3, "lido de novo, na mesma ordem");
        let vazio = Editor::da_letra("m".into(), &[], false);
        assert_eq!(vazio.resultado().expect_err("vazia"), "A letra está vazia");
    }
}
