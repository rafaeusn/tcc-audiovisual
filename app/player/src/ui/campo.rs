//! Os campos de texto do app (a busca do topo, o filtro da Biblioteca, a barra de comandos e a janela de playlist).
//!
//! As letras chegam pelo caminho de texto do sistema, não pelas teclas: assim funcionam os acentos com tecla
//! morta (´ + a = á), o teclado de outras línguas e o colar. As teclas de controle (Enter, Esc, setas, apagar)
//! continuam com quem cuida de cada campo. Só existe um campo ativo por vez, e o cursor fica sempre no fim.

use super::texto;
use crate::app::Player;
use crate::navegacao::Campo;
use crate::tema::Cores;
use crate::ui::medidas::px;
use gpui::{
    App, Bounds, Context, Div, ElementInputHandler, EntityInputHandler, FontWeight, Pixels, Point, SharedString,
    UTF16Selection, Window, canvas, div, prelude::*,
};
use std::ops::Range;

/// Quantas letras um campo aceita.
pub const MAXIMO_DE_LETRAS: usize = 64;

/// Posição em UTF-16 (como o sistema conta) para posição em bytes.
fn para_bytes(s: &str, utf16: usize) -> usize {
    let mut contadas = 0;
    for (i, c) in s.char_indices() {
        if contadas >= utf16 {
            return i;
        }
        contadas += c.len_utf16();
    }
    s.len()
}

fn para_utf16(s: &str, bytes: usize) -> usize {
    s[..bytes.min(s.len())].encode_utf16().count()
}

fn faixa_em_bytes(s: &str, utf16: &Range<usize>) -> Range<usize> {
    let inicio = para_bytes(s, utf16.start);
    inicio..para_bytes(s, utf16.end).max(inicio)
}

/// Troca `faixa` de `s` por `novo`, sem passar de [`MAXIMO_DE_LETRAS`] e sem caracteres de controle. Devolve
/// onde o texto novo ficou (em bytes).
pub fn trocar(s: &mut String, faixa: Range<usize>, novo: &str) -> Range<usize> {
    let faixa = faixa.start.min(s.len())..faixa.end.min(s.len());
    let sobra = MAXIMO_DE_LETRAS.saturating_sub(s.chars().count() - s[faixa.clone()].chars().count());
    let limpo: String = novo.chars().filter(|c| !c.is_control()).take(sobra).collect();
    let inicio = faixa.start;
    s.replace_range(faixa, &limpo);
    inicio..inicio + limpo.len()
}

impl Player {
    /// O editor da letra, quando ele está no modo de texto (então as letras vão para ele).
    fn editor_no_texto(&mut self) -> Option<&mut crate::editor_da_letra::Editor> {
        self.editor.as_mut().filter(|e| e.modo == crate::editor_da_letra::Modo::Texto && self.envio.is_none())
    }

    /// Manda o texto do sistema ao editor da letra (no modo de texto). As quebras de linha vêm pelo Enter, não por aqui.
    fn escrever_no_editor(&mut self, faixa: Option<&Range<usize>>, novo: &str, marcar: bool) -> bool {
        let Some(e) = self.editor_no_texto() else { return false };
        if let Some(f) = faixa
            && let Some(l) = e.linhas.get(e.atual)
        {
            e.marcado = Some(faixa_em_bytes(&l.texto, f));
        }
        let limpo: String = novo.chars().filter(|c| !c.is_control()).collect();
        if limpo.is_empty() && e.marcado.is_none() {
            return true;
        }
        e.escrever(&limpo, marcar);
        true
    }

    /// O texto do campo que está recebendo o teclado agora.
    fn campo_ativo(&mut self) -> Option<&mut String> {
        // Lido antes: depois dos empréstimos abaixo, `self` não pode mais ser lido inteiro.
        let campo = self.campo_no_teclado();
        if let Some(j) = self.janela_playlist.as_mut() {
            return Some(&mut j.nome);
        }
        if let Some(p) = self.paleta.as_mut() {
            return Some(&mut p.consulta);
        }
        campo.map(|c| self.buscas.do_campo_mut(c))
    }

    /// O campo ativo mudou de texto: cada campo reage do seu jeito.
    fn campo_mudou(&mut self) {
        if self.janela_playlist.is_some() {
            return;
        }
        if let Some(p) = self.paleta.as_mut() {
            p.selecionado = 0;
            if !p.letra {
                self.rolagem_paleta.scroll_to_item(0);
            }
        } else {
            match self.campo_no_teclado() {
                Some(Campo::Busca) => self.procurar(),
                Some(Campo::Biblioteca) => self.local.buscar(&self.buscas.biblioteca),
                None => {}
            }
        }
    }

    /// O texto do campo da página estava todo selecionado? (Deixa de estar.) A barra de comandos e a janela de
    /// playlist não selecionam.
    fn soltar_selecao(&mut self) -> bool {
        std::mem::take(&mut self.campo_selecionado) && self.janela_playlist.is_none() && self.paleta.is_none()
    }

    /// Põe `texto` no fim do campo ativo (o colar usa isto).
    pub(crate) fn escrever_no_campo(&mut self, texto: &str) {
        self.marcado = None;
        let selecionado = self.soltar_selecao();
        let Some(s) = self.campo_ativo() else { return };
        if selecionado {
            s.clear();
        }
        let fim = s.len();
        // Colar texto com quebras de linha: vira uma linha só.
        let texto = texto.replace(['\r', '\n', '\t'], " ");
        trocar(s, fim..fim, &texto);
        self.campo_mudou();
    }

    /// Apaga a última letra (ou tudo, com Ctrl).
    pub(crate) fn apagar_no_campo(&mut self, tudo: bool) {
        self.marcado = None;
        let selecionado = self.soltar_selecao();
        let Some(s) = self.campo_ativo() else { return };
        if tudo || selecionado {
            s.clear();
        } else {
            s.pop();
        }
        self.campo_mudou();
    }

    /// Cola o que está na área de transferência.
    pub(crate) fn colar_no_campo(&mut self, cx: &mut Context<Self>) {
        if let Some(texto) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.escrever_no_campo(&texto);
        }
    }

    /// Um elemento invisível que liga o caminho de texto do sistema ao campo. Vai dentro do campo (a janela de
    /// sugestões do teclado aparece ali).
    pub(crate) fn receber_texto(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entidade = cx.entity();
        let foco = self.foco.clone();
        canvas(
            |_, _, _| (),
            move |area, (), window: &mut Window, cx: &mut App| {
                window.handle_input(&foco, ElementInputHandler::new(area, entidade.clone()), cx);
            },
        )
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .size_full()
    }

    /// O texto do campo com o cursor colado nele, ou a frase de exemplo quando vazio. Texto mais largo que o
    /// campo some pela esquerda: o fim, onde se escreve, fica sempre à vista.
    pub(crate) fn conteudo_do_campo(
        c: &Cores,
        valor: &str,
        exemplo: &'static str,
        tamanho: f32,
        ativo: bool,
        selecionado: bool,
    ) -> Div {
        let cursor = div().w(px(2.0)).h(px(tamanho + 4.0)).flex_none().bg(c.texto);
        let corpo = div().flex_1().min_w(px(0.0)).h_full().flex().items_center().overflow_hidden();
        if valor.is_empty() {
            return corpo.when(ativo, |d| d.child(cursor)).child(
                texto(tamanho)
                    .flex_1()
                    .min_w(px(0.0))
                    .pl(px(if ativo { 4.0 } else { 0.0 }))
                    .text_color(c.texto_3)
                    .font_weight(FontWeight::MEDIUM)
                    .child(super::linha(exemplo)),
            );
        }
        corpo
            .justify_end()
            .child(
                texto(tamanho)
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .when(selecionado, |d| d.bg(super::com_alfa(c.texto, 0.22)))
                    .child(SharedString::from(valor.to_string())),
            )
            .when(ativo, |d| d.child(cursor.ml(px(1.0))))
            // Ocupa o resto: com texto curto, ele fica à esquerda; com texto longo, some e o fim aparece.
            .child(div().flex_1())
    }
}

impl EntityInputHandler for Player {
    fn text_for_range(
        &mut self,
        faixa: Range<usize>,
        ajustada: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if let Some(e) = self.editor_no_texto() {
            let s = e.linhas.get(e.atual)?.texto.as_str();
            let bytes = faixa_em_bytes(s, &faixa);
            *ajustada = Some(para_utf16(s, bytes.start)..para_utf16(s, bytes.end));
            return Some(s[bytes].to_string());
        }
        let s = self.campo_ativo()?;
        let bytes = faixa_em_bytes(s, &faixa);
        *ajustada = Some(para_utf16(s, bytes.start)..para_utf16(s, bytes.end));
        Some(s[bytes].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        if let Some(e) = self.editor_no_texto() {
            let s = e.linhas.get(e.atual)?.texto.as_str();
            let cursor = para_utf16(s, e.cursor);
            return Some(UTF16Selection { range: cursor..cursor, reversed: false });
        }
        let s = self.campo_ativo()?;
        let fim = s.encode_utf16().count();
        Some(UTF16Selection { range: fim..fim, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        if let Some(e) = self.editor.as_ref().filter(|e| e.modo == crate::editor_da_letra::Modo::Texto) {
            let m = e.marcado.clone()?;
            let s = e.linhas.get(e.atual)?.texto.as_str();
            return Some(para_utf16(s, m.start)..para_utf16(s, m.end));
        }
        let marcado = self.marcado.clone()?;
        let s = match (self.janela_playlist.as_ref(), self.paleta.as_ref()) {
            (Some(j), _) => j.nome.as_str(),
            (None, Some(p)) => p.consulta.as_str(),
            (None, None) => self.buscas.do_campo(self.campo_no_teclado()?),
        };
        Some(para_utf16(s, marcado.start)..para_utf16(s, marcado.end))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        if let Some(e) = self.editor_no_texto() {
            e.marcado = None;
        }
        self.marcado = None;
    }

    fn replace_text_in_range(
        &mut self,
        faixa: Option<Range<usize>>,
        novo: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.escrever_no_editor(faixa.as_ref(), novo, false) {
            return cx.notify();
        }
        let marcado = self.marcado.take();
        let selecionado = self.soltar_selecao() && faixa.is_none() && marcado.is_none();
        let Some(s) = self.campo_ativo() else { return };
        if selecionado {
            s.clear();
        }
        // Sem faixa: troca o que estava marcado (a tecla morta esperando a letra) ou escreve no fim.
        let alvo = match (faixa, marcado) {
            (Some(f), _) => faixa_em_bytes(s, &f),
            (None, Some(m)) => m,
            (None, None) => s.len()..s.len(),
        };
        trocar(s, alvo, novo);
        self.campo_mudou();
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        faixa: Option<Range<usize>>,
        novo: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.escrever_no_editor(faixa.as_ref(), novo, true) {
            return cx.notify();
        }
        let marcado = self.marcado.take();
        let selecionado = self.soltar_selecao() && faixa.is_none() && marcado.is_none();
        let Some(s) = self.campo_ativo() else { return };
        if selecionado {
            s.clear();
        }
        let alvo = match (faixa, marcado) {
            (Some(f), _) => faixa_em_bytes(s, &f),
            (None, Some(m)) => m,
            (None, None) => s.len()..s.len(),
        };
        let ficou = trocar(s, alvo, novo);
        self.marcado = (!ficou.is_empty()).then_some(ficou);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        area: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(area)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn utf16_e_bytes_com_acento_e_emoji() {
        let s = "aé🎵b";
        assert_eq!(para_bytes(s, 0), 0);
        assert_eq!(para_bytes(s, 2), 3);
        assert_eq!(para_bytes(s, 4), 7, "o emoji conta dois em UTF-16");
        assert_eq!(para_bytes(s, 99), s.len());
        assert_eq!(para_utf16(s, 7), 4);
        assert_eq!(faixa_em_bytes(s, &(1..2)), 1..3);
    }

    #[test]
    fn tecla_morta_vira_a_letra_com_acento() {
        // ´ fica marcado esperando; a letra seguinte troca o marcado por "á".
        let mut s = String::from("caf");
        let marcado = trocar(&mut s, 3..3, "´");
        assert_eq!(s, "caf´");
        trocar(&mut s, marcado, "é");
        assert_eq!(s, "café");
    }

    #[test]
    fn nao_passa_do_limite_nem_aceita_controle() {
        let mut s = "a".repeat(MAXIMO_DE_LETRAS - 1);
        let fim = s.len();
        trocar(&mut s, fim..fim, "xyz");
        assert_eq!(s.chars().count(), MAXIMO_DE_LETRAS);
        assert!(s.ends_with('x'));
        let mut t = String::new();
        trocar(&mut t, 0..0, "a\u{8}b\r");
        assert_eq!(t, "ab");
        // Trocar dentro do limite ainda funciona com o campo cheio.
        let fim = s.len();
        trocar(&mut s, fim - 1..fim, "ç");
        assert!(s.ends_with('ç'));
    }
}
