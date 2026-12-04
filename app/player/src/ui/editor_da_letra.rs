//! O editor de sincronia da letra, sobre a letra em tela cheia: no alto, Texto | Ritmo, "Por palavra", "Colar a letra" e o
//! atraso do toque; embaixo, as linhas com o tempo de cada uma. A confirmação do envio ao LRCLIB fica por cima.

use super::{icone, medidas};
use crate::app::{EstadoDoEnvio, PASSO_DO_TOQUE, Player};
use crate::editor_da_letra::{LinhaEditada, Modo};
use crate::ui::medidas::px;
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Hsla, SharedString, StyledText, TextRun, UnderlineStyle,
    WindowControlArea, div, font, hsla, prelude::*,
};
use std::ops::Range;

/// Sobre o visual escurecido o texto é sempre claro.
fn branco(a: f32) -> Hsla {
    hsla(0.0, 0.0, 1.0, a)
}

const PRETO: Hsla = Hsla { h: 0.0, s: 0.0, l: 0.0, a: 0.9 };

/// "0:12,50", ou "—" sem tempo.
fn tempo_da_linha(t: Option<f64>) -> String {
    match t {
        Some(t) => {
            let cs = (t.max(0.0) * 100.0).round() as u64;
            format!("{}:{:02},{:02}", cs / 6000, cs / 100 % 60, cs % 100)
        }
        None => "—".into(),
    }
}

/// Um trecho de texto com a cor, o fundo e o sublinhado dele.
fn trecho(len: usize, peso: FontWeight, cor: Hsla, fundo: Option<Hsla>, sublinhado: bool) -> TextRun {
    TextRun {
        len,
        font: gpui::Font { weight: peso, ..font(super::FONTE) },
        color: cor,
        background_color: fundo,
        underline: sublinhado.then_some(UnderlineStyle { thickness: gpui::px(1.5), color: Some(cor), wavy: false }),
        strikethrough: None,
    }
}

/// A linha que está sendo escrita, com o cursor (um bloco claro sobre a letra depois dele) e o trecho em composição
/// sublinhado (a tecla morta).
fn texto_com_cursor(texto: &str, cursor: usize, marcado: Option<Range<usize>>) -> StyledText {
    let mut cursor = cursor.min(texto.len());
    while !texto.is_char_boundary(cursor) {
        cursor -= 1;
    }
    let (mostrado, fim_do_cursor) = match texto[cursor..].chars().next() {
        Some(c) => (texto.to_string(), cursor + c.len_utf8()),
        None => (format!("{texto} "), cursor + 1),
    };
    let marcado = marcado.filter(|m| m.end <= texto.len() && texto.is_char_boundary(m.start));
    let mut cortes = vec![0, cursor, fim_do_cursor, mostrado.len()];
    if let Some(m) = &marcado {
        cortes.extend([m.start, m.end]);
    }
    cortes.sort_unstable();
    cortes.dedup();
    let runs = cortes
        .windows(2)
        .filter(|par| par[1] > par[0])
        .map(|par| {
            let no_cursor = par[0] >= cursor && par[1] <= fim_do_cursor;
            let sublinhado = marcado.as_ref().is_some_and(|m| par[0] >= m.start && par[1] <= m.end);
            if no_cursor {
                trecho(par[1] - par[0], FontWeight::SEMIBOLD, PRETO, Some(branco(0.9)), sublinhado)
            } else {
                trecho(par[1] - par[0], FontWeight::SEMIBOLD, branco(0.95), None, sublinhado)
            }
        })
        .collect::<Vec<_>>();
    StyledText::new(SharedString::from(mostrado)).with_runs(runs)
}

/// A linha atual no ritmo, por palavra: as marcadas claras, as outras apagadas e a próxima sublinhada.
fn texto_no_ritmo(linha: &LinhaEditada, proxima: usize) -> StyledText {
    let texto = &linha.texto;
    let mut comecos = Vec::new();
    let mut antes_espaco = true;
    for (b, c) in texto.char_indices() {
        if !c.is_whitespace() && antes_espaco {
            comecos.push(b);
        }
        antes_espaco = c.is_whitespace();
    }
    if comecos.is_empty() {
        return StyledText::new(SharedString::from(texto.clone()));
    }
    let mut runs = Vec::new();
    if comecos[0] > 0 {
        runs.push(trecho(comecos[0], FontWeight::SEMIBOLD, branco(0.55), None, false));
    }
    for (k, &b) in comecos.iter().enumerate() {
        let fim = comecos.get(k + 1).copied().unwrap_or(texto.len());
        let marcada = linha.palavras.get(k).copied().flatten().is_some();
        runs.push(trecho(fim - b, FontWeight::SEMIBOLD, branco(if marcada { 0.95 } else { 0.55 }), None, k == proxima));
    }
    StyledText::new(SharedString::from(texto.clone())).with_runs(runs)
}

impl Player {
    pub(crate) fn ver_editor_da_letra(&self, cx: &mut Context<Self>) -> Div {
        let Some(e) = self.editor.as_ref() else { return div() };
        let a = self.arranjo.janela;
        let w = a.w;
        let estreita = w < 760.0;
        let margem = if w >= 1100.0 {
            72.0
        } else if w >= 700.0 {
            40.0
        } else {
            20.0
        };
        let faixa = self.midia.faixa.clone().unwrap_or_default();
        let ocupado = self.envio.is_some();
        let falta = self.falta_para_enviar();

        let acao = |id: &'static str, caminho: &'static str, rotulo: &'static str, principal: bool, pode: bool| {
            medidas::apoio()
                .id(id)
                .h(px(40.0))
                .when(estreita, |d| d.w(px(40.0)).justify_center())
                .when(!estreita, |d| d.px(px(16.0)))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .rounded(px(medidas::PILULA))
                .font_weight(FontWeight::SEMIBOLD)
                .when(principal, |d| d.bg(branco(if pode { 0.92 } else { 0.4 })).text_color(PRETO))
                .when(!principal, |d| d.bg(branco(0.1)).text_color(branco(if pode { 0.92 } else { 0.45 })))
                .when(pode, |d| d.cursor_pointer().hover(|s| s.opacity(0.85)))
                .child(icone(caminho, medidas::ICONE_LINHA, if principal { PRETO } else { branco(0.92) }))
                .when(!estreita, |d| d.child(rotulo))
                .child(self.marca(id))
                .occlude()
        };
        let nome = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .child(medidas::corpo().font_weight(FontWeight::SEMIBOLD).text_color(branco(0.95)).child("Editar a letra"))
            .child(
                medidas::apoio()
                    .text_color(branco(0.6))
                    .child(super::linha(format!("{}, {}", faixa.titulo, faixa.artista))),
            );
        let topo = div()
            .flex_none()
            .relative()
            .h(px(72.0))
            .px(px(margem))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().absolute().top_0().left_0().size_full().window_control_area(WindowControlArea::Drag))
            .child(nome)
            .child(
                acao("editor-cancelar", "icones/x.svg", "Cancelar", false, !ocupado)
                    .on_hover(self.ao_pairar("editor-cancelar", None, "Cancelar (Esc)", cx))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.pedir_para_fechar_o_editor();
                        cx.notify();
                    })),
            )
            .child(
                acao("editor-enviar", "icones/globe.svg", "Enviar ao LRCLIB", false, !ocupado && falta.is_none())
                    .on_hover(self.ao_pairar("editor-enviar", None, falta.unwrap_or("Enviar ao LRCLIB"), cx))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if this.envio.is_none() {
                            this.preparar_envio();
                        }
                        cx.notify();
                    })),
            )
            .child(
                acao("editor-guardar", "icones/check.svg", "Guardar", true, !ocupado)
                    .on_hover(self.ao_pairar("editor-guardar", None, "Guardar (Ctrl S)", cx))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if this.envio.is_none() {
                            this.guardar_edicao();
                        }
                        cx.notify();
                    })),
            );

        // Os controles: o modo, a palavra por palavra, colar e o atraso do toque.
        let modo = |id: &'static str, rotulo: &'static str, m: Modo| {
            let ativo = e.modo == m;
            medidas::apoio()
                .id(id)
                .h(px(36.0))
                .px(px(14.0))
                .flex()
                .flex_none()
                .items_center()
                .rounded(px(medidas::PILULA))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(ativo, |d| d.bg(branco(0.9)).text_color(PRETO))
                .when(!ativo, |d| d.text_color(branco(0.75)).hover(|s| s.bg(branco(0.12))))
                .child(rotulo)
                .occlude()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.trocar_modo_do_editor(m);
                    cx.notify();
                }))
        };
        let pilula = |id: &'static str, caminho: &'static str, rotulo: &'static str, ligada: bool| {
            medidas::apoio()
                .id(id)
                .h(px(36.0))
                .px(px(14.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .rounded(px(medidas::PILULA))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .text_color(branco(0.85))
                .when(ligada, |d| d.bg(branco(0.2)))
                .when(!ligada, |d| d.bg(branco(0.08)))
                .hover(|s| s.bg(branco(0.24)))
                .child(icone(caminho, medidas::ICONE_MIUDO, branco(0.85)))
                .child(rotulo)
                .occlude()
        };
        let passo = |id: &'static str, caminho: &'static str, s: f64| {
            div()
                .id(id)
                .size(px(32.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(medidas::PILULA))
                .cursor_pointer()
                .hover(|st| st.bg(branco(0.14)))
                .child(icone(caminho, medidas::ICONE_MIUDO, branco(0.8)))
                .occlude()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(e) = this.editor.as_mut() {
                        e.atraso_do_toque = ((e.atraso_do_toque + s) * 100.0).round().clamp(-50.0, 50.0) / 100.0;
                    }
                    cx.notify();
                }))
        };
        let atraso = format!("{:.2} s", e.atraso_do_toque).replace('.', ",");
        let controles = div()
            .flex_none()
            .px(px(margem))
            .pb(px(12.0))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(4.0))
                    .p(px(2.0))
                    .rounded(px(medidas::PILULA))
                    .bg(branco(0.08))
                    .child(modo("editor-texto", "Texto", Modo::Texto))
                    .child(modo("editor-ritmo", "Ritmo", Modo::Ritmo)),
            )
            .child(pilula("editor-por-palavra", "icones/lyrics.svg", "Por palavra", e.por_palavra).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(e) = this.editor.as_mut() {
                        e.por_palavra = !e.por_palavra;
                    }
                    cx.notify();
                }),
            ))
            .child(pilula("editor-colar", "icones/copiar.svg", "Colar a letra", false).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    match cx.read_from_clipboard().and_then(|c| c.text()).filter(|t| !t.trim().is_empty()) {
                        Some(texto) => {
                            if let Some(e) = this.editor.as_mut() {
                                e.colar(&texto);
                            }
                        }
                        None => this.avisar("Copie a letra antes de colar"),
                    }
                    cx.notify();
                },
            )))
            .when(e.modo == Modo::Ritmo, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.0))
                        .child(medidas::apoio().text_color(branco(0.7)).child("Atraso do toque"))
                        .child(passo("editor-toque-menos", "icones/minus.svg", -PASSO_DO_TOQUE))
                        .child(
                            crate::ui::mono()
                                .w(px(64.0))
                                .flex_none()
                                .text_center()
                                .text_color(branco(0.8))
                                .child(atraso),
                        )
                        .child(passo("editor-toque-mais", "icones/plus.svg", PASSO_DO_TOQUE)),
                )
            });
        let ajuda = match e.modo {
            Modo::Texto => "Escreva ou cole a letra; Enter quebra a linha. Sem tempos, ela fica como letra de texto.",
            Modo::Ritmo if e.por_palavra => {
                "Espaço marca a próxima palavra, Enter passa à próxima linha, Backspace desfaz, ← → acertam a linha"
            }
            Modo::Ritmo => "Espaço marca a linha, Enter passa à próxima, Backspace desfaz, ← → acertam a linha",
        };

        // A lista das linhas: rola até a atual quando ela muda. As linhas são filhas diretas da
        // área que rola, porque o `scroll_to_item` conta os filhos dela.
        if self.editor_mostrado.get() != Some(e.atual) {
            self.rolagem_do_editor.scroll_to_item(e.atual);
            self.editor_mostrado.set(Some(e.atual));
        }
        let no_texto = e.modo == Modo::Texto;
        let linhas: Vec<AnyElement> = e
            .linhas
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let atual = i == e.atual;
                let texto: AnyElement = if atual && no_texto {
                    div()
                        .relative()
                        .child(texto_com_cursor(&l.texto, e.cursor, e.marcado.clone()))
                        .child(self.receber_texto(cx))
                        .into_any_element()
                } else if atual && e.por_palavra && !l.texto.trim().is_empty() {
                    texto_no_ritmo(l, e.proxima_palavra()).into_any_element()
                } else {
                    let cor = branco(if atual {
                        0.95
                    } else if l.t.is_some() {
                        0.75
                    } else {
                        0.5
                    });
                    div()
                        .text_color(cor)
                        .when(atual, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(if l.texto.is_empty() { " ".to_string() } else { l.texto.clone() })
                        .into_any_element()
                };
                medidas::corpo()
                    .id(("editor-linha", i))
                    .max_w(px(1100.0))
                    .flex()
                    .items_start()
                    .gap(px(16.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded(px(medidas::RAIO_CONTROLE))
                    .cursor_pointer()
                    .when(atual, |d| d.bg(branco(0.12)))
                    .when(!atual, |d| d.hover(|s| s.bg(branco(0.06))))
                    .child(
                        crate::ui::mono()
                            .w(px(84.0))
                            .flex_none()
                            // A fonte mono é menor: desce para ficar na linha do texto.
                            .pt(px(3.0))
                            .text_color(branco(if l.t.is_some() { 0.7 } else { 0.35 }))
                            .child(tempo_da_linha(l.t)),
                    )
                    .child(div().flex_1().min_w(px(0.0)).child(texto))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.escolher_linha_do_editor(i);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let lista = div()
            .id("editor-linhas")
            .flex_1()
            .min_h(px(0.0))
            .px(px(margem))
            .overflow_y_scroll()
            .track_scroll(&self.rolagem_do_editor)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .pb(px(24.0))
            .children(linhas);

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .flex_col()
            // O visual fica por baixo, bem escurecido: aqui se lê e se escreve.
            .bg(hsla(0.0, 0.0, 0.0, 0.86))
            .child(topo)
            .child(controles)
            .child(
                medidas::apoio()
                    .flex_none()
                    .px(px(margem))
                    .pb(px(12.0))
                    .text_color(branco(0.6))
                    .child(super::linha(ajuda)),
            )
            .child(lista)
            .children(self.ver_confirmacao_do_envio(cx))
    }

    /// A confirmação do envio ao LRCLIB: o que vai, e que fica público.
    fn ver_confirmacao_do_envio(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        let envio = self.envio.as_ref()?;
        let enviando = *envio == EstadoDoEnvio::Enviando;
        let dados = match envio {
            EstadoDoEnvio::Confirmar(p) => Some(p),
            EstadoDoEnvio::Enviando => None,
        };
        let linha = |rotulo: &'static str, valor: String| {
            div()
                .flex()
                .gap(px(12.0))
                .child(medidas::apoio().w(px(80.0)).flex_none().text_color(branco(0.55)).child(rotulo))
                .child(medidas::apoio().flex_1().min_w(px(0.0)).text_color(branco(0.92)).child(super::linha(valor)))
        };
        let corpo = match dados {
            Some(p) => {
                let n = p.simples.lines().filter(|l| !l.trim().is_empty()).count();
                let como = if p.sincronizada.is_some() { "com os tempos" } else { "só o texto" };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(linha("Música", p.titulo.clone()))
                    .child(linha("Artista", p.artista.clone()))
                    .child(linha("Álbum", p.album.clone()))
                    .child(linha("Duração", super::tempo(p.duracao_s)))
                    .child(linha("Letra", format!("{n} linhas, {como}")))
            }
            None => div().child(medidas::apoio().text_color(branco(0.8)).child(
                "Enviando... O LRCLIB pede uma conta ao computador antes de aceitar, e isso leva uns segundos.",
            )),
        };
        let botao = |id: &'static str, rotulo: &'static str, principal: bool| {
            medidas::apoio()
                .id(id)
                .h(px(40.0))
                .px(px(18.0))
                .flex()
                .flex_none()
                .items_center()
                .rounded(px(medidas::PILULA))
                .font_weight(FontWeight::SEMIBOLD)
                .when(principal, |d| d.bg(branco(if enviando { 0.4 } else { 0.92 })).text_color(PRETO))
                .when(!principal, |d| d.bg(branco(0.1)).text_color(branco(if enviando { 0.45 } else { 0.92 })))
                .when(!enviando, |d| d.cursor_pointer().hover(|s| s.opacity(0.85)))
                .child(rotulo)
        };
        Some(
            div()
                .id("editor-confirmar-fundo")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0.0, 0.0, 0.0, 0.55))
                .occlude()
                .child(
                    div()
                        .w(px(440.0))
                        .max_w_full()
                        .m(px(20.0))
                        .p(px(24.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .rounded(px(medidas::RAIO_CARTAO))
                        .bg(hsla(0.0, 0.0, 0.11, 1.0))
                        .border_1()
                        .border_color(branco(0.12))
                        .child(
                            medidas::destaque()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(branco(0.95))
                                .child(if enviando { "Enviando ao LRCLIB" } else { "Enviar ao LRCLIB?" }),
                        )
                        .child(corpo)
                        .child(
                            medidas::apoio()
                                .text_color(branco(0.7))
                                .child("A letra fica pública no LRCLIB, para qualquer app."),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(botao("editor-confirmar-cancelar", "Cancelar", false).on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        if this.envio != Some(EstadoDoEnvio::Enviando) {
                                            this.envio = None;
                                        }
                                        cx.notify();
                                    },
                                )))
                                .child(
                                    botao(
                                        "editor-confirmar-enviar",
                                        if enviando { "Enviando..." } else { "Enviar" },
                                        true,
                                    )
                                    .on_click(cx.listener(
                                        |this, _: &ClickEvent, _, cx| {
                                            this.enviar_ao_lrclib(cx);
                                        },
                                    )),
                                ),
                        ),
                ),
        )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tempo_da_linha_com_virgula() {
        assert_eq!(tempo_da_linha(Some(12.5)), "0:12,50");
        assert_eq!(tempo_da_linha(Some(62.556)), "1:02,56");
        assert_eq!(tempo_da_linha(None), "—");
    }
}
