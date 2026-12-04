//! A letra em tela cheia: o visual ocupa a janela inteira, escurecido, e a letra rola grande por cima, a linha de
//! agora enchendo como num karaokê. Abre pelo módulo Letra, pela barra de comandos ou pela tecla Y; Esc fecha.

use super::{icone, letra_enchendo_em, linha_da_letra, medidas};
use crate::app::{PASSO_DA_LETRA, Player};
use crate::bolinha;
use crate::cartao_da_letra::{AcaoDoCartao, MAXIMO_DE_LINHAS};
use crate::letra_estilo::{Aparencia, aparencia};
use crate::letrista::Situacao;
use crate::ui::medidas::px;
use gpui::{
    AnyElement, App, BorderStyle, Bounds, BoxShadow, ClickEvent, Context, Div, Font, FontWeight, Hsla,
    ScrollWheelEvent, SharedString, TextRun, WeakEntity, Window, WindowControlArea, canvas, div, fill, font, hsla,
    linear_color_stop, linear_gradient, outline, point, prelude::*, size,
};
use nucleo::Comando;
use std::collections::BTreeSet;
use std::time::Instant;

/// Sobre o visual o texto é sempre claro: o fundo dele é escuro em qualquer tema.
fn branco(a: f32) -> Hsla {
    hsla(0.0, 0.0, 1.0, a)
}

impl Player {
    pub(crate) fn ver_letra_cheia(&self, cx: &mut Context<Self>) -> Div {
        if self.editor.is_some() {
            return self.ver_editor_da_letra(cx);
        }
        let a = self.arranjo.janela;
        let (w, h) = (a.w, a.h);
        let margem = if w >= 1100.0 {
            72.0
        } else if w >= 700.0 {
            40.0
        } else {
            20.0
        };
        let faixa = self.midia.faixa.clone().unwrap_or_default();

        let botao = |id: &'static str, caminho: &'static str, dica: &'static str| {
            div()
                .id(id)
                .size(px(40.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(medidas::PILULA))
                .cursor_pointer()
                .bg(hsla(0.0, 0.0, 1.0, 0.08))
                .hover(|s| s.bg(hsla(0.0, 0.0, 1.0, 0.18)))
                .child(icone(caminho, medidas::ICONE_LINHA, branco(0.9)))
                .child(self.marca(id))
                .occlude()
                .on_hover(self.ao_pairar(id, None, dica, cx))
        };

        let nome = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .child(
                medidas::corpo()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(branco(0.95))
                    .child(super::linha(faixa.titulo.clone())),
            )
            .child(medidas::apoio().text_color(branco(0.6)).child(super::linha(faixa.artista.clone())));
        // O topo arrasta a janela (sem a barra de título do Player); os botões ficam fora do arrasto.
        let topo = div()
            .flex_none()
            .relative()
            .h(px(72.0))
            .px(px(margem))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(div().absolute().top_0().left_0().size_full().window_control_area(WindowControlArea::Drag))
            .child(nome)
            .when(self.cartao.is_none(), |d| {
                d.child(botao("letra-cheia-compartilhar", "icones/compartilhar.svg", "Compartilhar a letra").on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.compartilhar_letra();
                        cx.notify();
                    }),
                ))
            })
            .when(self.cartao.is_none(), |d| {
                d.child(botao("letra-cheia-editar", "icones/editar.svg", "Editar a letra").on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.abrir_editor_da_letra(cx);
                        cx.notify();
                    },
                )))
            })
            .child(botao("letra-cheia-buscar", "icones/search.svg", "Buscar outra letra").on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.abrir_busca_de_letra();
                    cx.notify();
                },
            )))
            .child(botao("letra-cheia-fechar", "icones/x.svg", "Fechar a letra (Esc)").on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.executar(Comando::LetraTelaCheia, window, cx)),
            ));

        let meio_h = (h - 72.0 - 64.0).max(120.0);
        let (corpo, rodape) = self.corpo_da_letra_cheia(w - 2.0 * margem, meio_h, cx);
        let rodape = if self.cartao.is_some() { self.rodape_do_cartao(w < 760.0, cx) } else { rodape };

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .flex_col()
            // O visual continua por baixo, escurecido para a letra ler bem; mais escuro em cima e embaixo, onde
            // ficam o nome da música e os botões.
            .bg(linear_gradient(
                180.0,
                linear_color_stop(hsla(0.0, 0.0, 0.0, 0.78), 0.0),
                linear_color_stop(hsla(0.0, 0.0, 0.0, 0.52), 0.5),
            ))
            .child(topo)
            .child(div().flex_1().min_h(px(0.0)).px(px(margem)).child(corpo))
            .child(
                div()
                    .flex_none()
                    .h(px(64.0))
                    .px(px(margem))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .bg(hsla(0.0, 0.0, 0.0, 0.35))
                    .children(rodape),
            )
    }

    /// As linhas da letra (ou a frase no lugar dela) e o que vai no rodapé.
    fn corpo_da_letra_cheia(&self, largura: f32, altura: f32, cx: &mut Context<Self>) -> (AnyElement, Vec<AnyElement>) {
        let aviso = |frase: &'static str| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(medidas::destaque().text_color(branco(0.7)).child(frase))
                .into_any_element()
        };
        if self.midia.faixa.as_ref().is_none_or(|f| f.titulo.is_empty()) {
            return (aviso("Toque uma música em qualquer app para ver a letra."), Vec::new());
        }
        if !self.modulo_ativo(crate::catalogo::ID_LETRA) {
            return (aviso("Ligue o módulo Letra na Loja para ver a letra aqui."), Vec::new());
        }
        let desta_faixa = self.chave_letra.as_deref() == Some(self.letra.chave.as_str());
        let letra = match (&self.letra.situacao, desta_faixa) {
            (Situacao::Achou(l), true) => l.clone(),
            (Situacao::SemLetra, true) => return (aviso("Não achei a letra desta música."), Vec::new()),
            (Situacao::SemRede, true) => return (aviso("Sem conexão para buscar a letra."), Vec::new()),
            _ => return (aviso("Procurando a letra..."), Vec::new()),
        };
        if letra.linhas.is_empty() {
            return (aviso("Faixa instrumental."), Vec::new());
        }

        let linhas = &letra.linhas;
        let n = linhas.len();
        let tempo = self.tempo_da_letra();
        let atual = match (letra.sincronizada, tempo) {
            (true, Some((t, _))) => letras::linha_em(linhas, t),
            (false, Some((t, d))) => Some((((t / d).clamp(0.0, 1.0) * n as f64) as usize).min(n - 1)),
            (_, None) => None,
        };
        // Escolhendo as linhas do cartão, a letra fica parada e sem o karaokê.
        let escolhendo = self.cartao.as_ref().map(|e| &e.linhas);
        let destaque = letra.sincronizada && tempo.is_some() && escolhendo.is_none();
        // A pessoa pode rolar para ler para trás: a letra fica lá alguns segundos e volta à linha cantada.
        let cantada = atual.map_or(-0.8, |i| i as f32);
        let alvo = self.rolagem_letra.alvo(cantada, Instant::now()).clamp(-0.8, (n.max(1) - 1) as f32);
        let chave = ("letra-cheia", 0);
        if self.anim.mola_atual(chave).is_none_or(|v| (v - alvo).abs() > 6.0) {
            self.anim.definir_mola(chave, alvo);
        }
        let reduzido = self.movimento_reduzido || self.ajustes.modo_seguro;
        let pos = if reduzido { alvo } else { self.anim.mola_amortecida(chave, alvo, 0.5, 0.86) };
        let t = tempo.map_or(0.0, |(t, _)| t);
        let base = (largura / 22.0).clamp(24.0, 52.0) * f32::from(self.ajustes.letra_tamanho) / 100.0;
        let caixa = self.linhas_da_letra_cheia(DesenhoDaLetra {
            linhas,
            pos,
            t,
            atual,
            destaque,
            largura: largura.min(1100.0),
            altura,
            aparencia: aparencia(self.ajustes.letra_estilo),
            base,
            bolinha: self.ajustes.letra_bolinha,
            reduzido,
            com_extras: escolhendo.is_none(),
            escolha: escolhendo.map(|linhas| Escolhendo { linhas, jogador: cx.weak_entity() }),
            app: cx,
        });
        let caixa = div().id("letra-cheia-linhas").size_full().child(caixa).on_scroll_wheel(cx.listener(
            |this, ev: &ScrollWheelEvent, _, cx| {
                let dy = f32::from(ev.delta.pixel_delta(gpui::px(48.0)).y);
                // Rodinha para cima (dy positivo) volta na letra: uma linha a cada clique.
                this.rolagem_letra.rolar(-dy / 48.0, Instant::now());
                cx.notify();
            },
        ));
        let corpo = div().size_full().max_w(px(1100.0)).child(caixa).into_any_element();

        let de_onde = letra.fonte.as_deref().unwrap_or("LRCLIB");
        let palavra = linhas.iter().any(|l| !l.palavras.is_empty());
        let fonte = if !letra.sincronizada {
            format!("Letra: {de_onde}, sem os tempos")
        } else if tempo.is_none() {
            format!("Letra: {de_onde}. Este app não informa a posição da música")
        } else if palavra {
            format!("Letra: {de_onde}, palavra por palavra")
        } else {
            format!("Letra: {de_onde}")
        };
        let mut rodape = vec![
            div()
                .id("letra-cheia-fonte")
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .cursor_pointer()
                .child(medidas::apoio().min_w(px(0.0)).text_color(branco(0.55)).child(super::linha(fonte)))
                .child(icone("icones/chev-d.svg", medidas::ICONE_MIUDO, branco(0.55)))
                .occlude()
                .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.abrir_menu(this.alvo_da_fonte_da_letra(), ev.position());
                    cx.notify();
                }))
                .into_any_element(),
        ];
        if destaque {
            let passo = |id: &'static str, caminho: &'static str, s: f32| {
                div()
                    .id(id)
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(medidas::PILULA))
                    .cursor_pointer()
                    .hover(|st| st.bg(hsla(0.0, 0.0, 1.0, 0.14)))
                    .child(icone(caminho, medidas::ICONE_LINHA, branco(0.8)))
                    .child(self.marca(id))
                    .on_hover(self.ao_pairar(
                        id,
                        None,
                        if s < 0.0 { "Atrasar a letra" } else { "Adiantar a letra" },
                        cx,
                    ))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.deslocar_letra(s);
                        cx.notify();
                    }))
                    .into_any_element()
            };
            let valor = if self.atraso_letra.abs() < 0.05 {
                "0,0 s".to_string()
            } else {
                format!("{:+.1} s", self.atraso_letra).replace('.', ",")
            };
            rodape.push(passo("letra-cheia-atrasar", "icones/minus.svg", -PASSO_DA_LETRA));
            rodape.push(
                crate::ui::mono()
                    .w(px(52.0))
                    .flex_none()
                    .text_center()
                    .text_color(branco(0.75))
                    .child(valor)
                    .into_any_element(),
            );
            rodape.push(passo("letra-cheia-adiantar", "icones/plus.svg", PASSO_DA_LETRA));
        }
        (corpo, rodape)
    }
}

/// O menor tamanho, em proporção do pedido, a que uma linha longa encolhe para caber em duas linhas.
const ESCALA_MINIMA: f32 = 0.45;

/// Quanto o tamanho `fonte` precisa encolher (1 = nada) para o texto caber em `max_linhas`; `em_linhas(tamanho)` diz em
/// quantas linhas ele fica. Encolhe 8% por vez, até `piso`.
pub(crate) fn escala_que_cabe(
    fonte: f32,
    max_linhas: usize,
    piso: f32,
    mut em_linhas: impl FnMut(f32) -> usize,
) -> f32 {
    let mut escala = 1.0;
    while escala > piso && em_linhas(fonte * escala) > max_linhas {
        escala = (escala * 0.92_f32).max(piso);
    }
    escala
}

/// Em quantas linhas o texto fica numa largura, nesta fonte e neste tamanho (as duas medidas das telas).
fn linhas_do_texto(
    app: &App,
    texto: &str,
    familia: &'static str,
    peso: FontWeight,
    tamanho: f32,
    largura: f32,
) -> usize {
    let mut quebra = app.text_system().line_wrapper(Font { weight: peso, ..font(familia) }, px(tamanho));
    quebra.wrap_line(&[gpui::LineFragment::text(texto)], px(largura)).count() + 1
}

/// O que a função de desenho das linhas precisa saber.
pub(crate) struct DesenhoDaLetra<'a> {
    pub linhas: &'a [letras::Linha],
    /// A posição da letra (a linha no meio, fracionária enquanto desliza).
    pub pos: f32,
    pub t: f64,
    pub atual: Option<usize>,
    /// A letra anda com a música (sincronizada e com o tempo do app).
    pub destaque: bool,
    pub largura: f32,
    pub altura: f32,
    pub aparencia: Aparencia,
    /// O tamanho de base da linha cantada, já com o ajuste de tamanho.
    pub base: f32,
    pub bolinha: bool,
    pub reduzido: bool,
    /// Mostrar a tradução ou as letras latinas embaixo de cada linha.
    pub com_extras: bool,
    /// Escolhendo as linhas do cartão: cada linha vira um botão.
    pub escolha: Option<Escolhendo<'a>>,
    /// Para medir o texto (a linha longa encolhe para caber).
    pub app: &'a App,
}

/// As linhas marcadas para o cartão e quem recebe o clique numa linha.
pub(crate) struct Escolhendo<'a> {
    pub linhas: &'a BTreeSet<usize>,
    pub jogador: WeakEntity<Player>,
}

/// O começo (em bytes) e o fim sem os espaços (em bytes) de cada palavra marcada na linha.
fn trechos_das_palavras(texto: &str, palavras: &[letras::Palavra]) -> Vec<(f64, usize, usize)> {
    let bytes: Vec<usize> = texto.char_indices().map(|(b, _)| b).chain(std::iter::once(texto.len())).collect();
    let mut v = Vec::new();
    for (i, p) in palavras.iter().enumerate() {
        let Some(&comeco) = bytes.get(p.letra) else { continue };
        let fim_letra = palavras.get(i + 1).map_or(bytes.len() - 1, |q| q.letra.min(bytes.len() - 1));
        let fim = bytes.get(fim_letra).copied().unwrap_or(texto.len());
        let fim = comeco + texto[comeco..fim.max(comeco)].trim_end().len();
        v.push((p.t, comeco, fim.max(comeco)));
    }
    v
}

impl Player {
    /// As linhas da letra em tela cheia (e da prévia das Configurações), no estilo escolhido, com a bolinha.
    pub(crate) fn linhas_da_letra_cheia(&self, d: DesenhoDaLetra<'_>) -> Div {
        let DesenhoDaLetra { linhas, pos, t, atual, destaque, largura, altura, aparencia: ap, base, app, .. } = d;
        let n = linhas.len();
        let peso = FontWeight(f32::from(ap.peso));
        let fonte_de = |longe: f32| ap.tamanho(base, longe);
        let (fonte_atual, fonte_vizinha) = (fonte_de(0.0), fonte_de(1.0));
        let extras = d.com_extras && self.letra_tem_extras();
        let banda = |fonte: f32| fonte * 1.18 * 2.0 + if extras { fonte * 0.62 * 1.3 + 6.0 } else { 0.0 } + 20.0;
        // Escolhendo as linhas do cartão, todas ficam do mesmo tamanho, menores, para caberem mais à vista.
        let fonte_da_escolha = (fonte_vizinha * 0.75).max(18.0);
        let (faixa_atual, faixa_vizinha) = if d.escolha.is_some() {
            (banda(fonte_da_escolha), banda(fonte_da_escolha))
        } else {
            (banda(fonte_atual), banda(fonte_vizinha))
        };
        let meio = altura * 0.4;
        let mut caixa = div().relative().w(px(largura)).h(px(altura)).overflow_hidden();
        let primeira = (pos.floor() as i64 - 4).max(0) as usize;
        for k in primeira..(primeira + 11).min(n) {
            let dist = k as f32 - pos;
            let longe = dist.abs();
            let marcada = d.escolha.as_ref().is_some_and(|e| e.linhas.contains(&k));
            let perto = longe.min(1.0);
            let faixa = faixa_atual + (faixa_vizinha - faixa_atual) * perto;
            let fonte = if d.escolha.is_some() { fonte_da_escolha } else { fonte_de(longe) };
            // A linha que não cabe em duas linhas no tamanho da cantada encolhe (o GPUI cortaria o resto sem aviso). A
            // proporção sai do maior tamanho, então a linha encolhe por igual enquanto desliza.
            let fonte = if linhas[k].texto.trim().is_empty() {
                fonte
            } else {
                let maior = if d.escolha.is_some() { fonte_da_escolha } else { fonte_atual };
                // Escolhendo, a linha marcada tem as margens do botão e o ✓.
                let margens = if d.escolha.is_some() { 68.0 } else { 0.0 };
                let em_linhas = |f: f32| linhas_do_texto(app, &linhas[k].texto, ap.familia, peso, f, largura - margens);
                fonte * escala_que_cabe(maior, 2, ESCALA_MINIMA, em_linhas)
            };
            let y = if longe <= 1.0 {
                dist * (faixa_atual + faixa_vizinha) / 2.0
            } else {
                dist.signum() * ((faixa_atual + faixa_vizinha) / 2.0 + (longe - 1.0) * faixa_vizinha)
            };
            // Escolhendo, todas as linhas à vista ficam legíveis (as marcadas, fortes); as cortadas na borda esmaecem.
            let alfa = match &d.escolha {
                Some(_) => {
                    let topo = meio + y - faixa / 2.0;
                    let visivel = (((topo + faixa).min(altura) - topo.max(0.0)) / faixa).clamp(0.0, 1.0);
                    (if marcada { 1.0 } else { 0.6 }) * visivel * visivel
                }
                None => ap.alfa(longe),
            };
            if alfa <= 0.01 {
                continue;
            }
            let principal = div()
                .w_full()
                .font_family(ap.familia)
                .text_size(px(fonte))
                .line_height(px(fonte * 1.18))
                .font_weight(peso)
                .line_clamp(2);
            let principal = if destaque {
                let (conteudo, cantado) = linha_da_letra(linhas, k, atual, t);
                principal.child(letra_enchendo_em(
                    conteudo,
                    cantado,
                    branco(alfa),
                    branco(alfa.min(0.34)),
                    peso,
                    ap.familia,
                ))
            } else {
                let frase: SharedString =
                    if linhas[k].texto.is_empty() { "· · ·".into() } else { linhas[k].texto.clone().into() };
                principal.text_color(branco(alfa.min(0.8))).child(frase)
            };
            let cantada = Some(k) == atual;
            // A bolinha vai por cima da linha cantada, quando ela tem o tempo de cada palavra.
            let com_bolinha = d.bolinha && destaque && cantada && !linhas[k].palavras.is_empty();
            let principal = div()
                .relative()
                .w_full()
                .child(principal)
                .when(com_bolinha, |w| w.child(self.desenho_da_bolinha(linhas, k, t, fonte, ap, d.reduzido)));
            // Escolhendo, a linha (com texto) vira um botão: o fundo claro e o ✓ em volta do texto quando marcada.
            let principal = match &d.escolha {
                Some(e) if !linhas[k].texto.trim().is_empty() => {
                    let jogador = e.jogador.clone();
                    principal
                        .px(px(16.0))
                        .py(px(8.0))
                        .rounded(px(medidas::RAIO_CARTAO))
                        .when(marcada, |l| {
                            l.pr(px(52.0)).bg(branco(0.14 * alfa)).child(
                                div().absolute().top_0().bottom_0().right(px(16.0)).flex().items_center().child(icone(
                                    "icones/check.svg",
                                    medidas::ICONE_LINHA,
                                    branco(0.95 * alfa),
                                )),
                            )
                        })
                        .id(("cartao-linha", k))
                        .cursor_pointer()
                        .hover(|l| l.bg(branco(if marcada { 0.18 } else { 0.07 })))
                        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            let _ = jogador.update(cx, |this, cx| {
                                this.alternar_linha_do_cartao(k);
                                cx.notify();
                            });
                        })
                        .into_any_element()
                }
                _ => principal.into_any_element(),
            };
            let extra = if extras { self.extra_da_linha(k, &linhas[k].texto) } else { None }.map(|e| {
                div()
                    .w_full()
                    .text_size(px(fonte * 0.62))
                    .line_height(px(fonte * 0.62 * 1.3))
                    .line_clamp(1)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(branco(alfa * 0.62))
                    .child(e)
            });
            let mut linha = div()
                .absolute()
                .left_0()
                .w_full()
                .top(px(meio + y - faixa / 2.0))
                .h(px(faixa))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(6.0))
                .child(principal)
                .children(extra);
            // O Brilho: uma luz clara e larga atrás da linha cantada (o GPUI não desfoca texto, mas desfoca sombra).
            if ap.brilho && cantada {
                linha = linha.shadow(vec![BoxShadow {
                    color: branco(0.10),
                    offset: point(gpui::px(0.0), gpui::px(0.0)),
                    blur_radius: gpui::px(fonte * 1.6),
                    spread_radius: gpui::px(-fonte * 0.4),
                }]);
            }
            caixa = caixa.child(linha);
        }
        caixa
    }

    /// O rodapé enquanto escolhe as linhas do cartão: quantas, o formato e as ações.
    fn rodape_do_cartao(&self, estreita: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(escolha) = self.cartao.as_ref() else { return Vec::new() };
        let n = escolha.linhas.len();
        let ocupado = self.fazendo_cartao;
        let quantas = match n {
            0 => "Clique nas linhas para escolher".to_string(),
            1 => format!("1 de {MAXIMO_DE_LINHAS} linhas"),
            n => format!("{n} de {MAXIMO_DE_LINHAS} linhas"),
        };
        let formato = |id: &'static str, rotulo: &'static str, f: cartao::Formato| {
            let ativo = escolha.formato == f;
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
                .when(ativo, |d| d.bg(branco(0.9)).text_color(hsla(0.0, 0.0, 0.0, 0.9)))
                .when(!ativo, |d| d.text_color(branco(0.75)).hover(|s| s.bg(branco(0.12))))
                .child(rotulo)
                .occlude()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(e) = this.cartao.as_mut() {
                        e.formato = f;
                    }
                    cx.notify();
                }))
        };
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
                .when(principal, |d| d.bg(branco(if pode { 0.92 } else { 0.4 })).text_color(hsla(0.0, 0.0, 0.0, 0.9)))
                .when(!principal, |d| d.bg(branco(0.1)).text_color(branco(if pode { 0.92 } else { 0.45 })))
                .when(pode, |d| d.cursor_pointer().hover(|s| s.opacity(0.85)))
                .child(icone(
                    caminho,
                    medidas::ICONE_LINHA,
                    if principal { hsla(0.0, 0.0, 0.0, 0.85) } else { branco(if pode { 0.92 } else { 0.45 }) },
                ))
                .when(!estreita, |d| d.child(rotulo))
                .child(self.marca(id))
                .occlude()
                .on_hover(self.ao_pairar(id, None, rotulo, cx))
        };
        vec![
            medidas::apoio()
                .flex_1()
                .min_w(px(0.0))
                .text_color(branco(0.7))
                .child(super::linha(if ocupado { "Fazendo a imagem...".to_string() } else { quantas }))
                .into_any_element(),
            div()
                .flex()
                .flex_none()
                .gap(px(4.0))
                .p(px(2.0))
                .rounded(px(medidas::PILULA))
                .bg(branco(0.08))
                .child(formato("cartao-quadrado", "Quadrado", cartao::Formato::Quadrado))
                .child(formato("cartao-story", "Story", cartao::Formato::Story))
                .into_any_element(),
            acao("cartao-copiar", "icones/copiar.svg", "Copiar imagem", true, n > 0 && !ocupado)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.fazer_cartao(AcaoDoCartao::Copiar, cx)))
                .into_any_element(),
            acao("cartao-salvar", "icones/salvar.svg", "Salvar imagem", false, n > 0 && !ocupado)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if this.cartao.as_ref().is_some_and(|e| !e.linhas.is_empty()) && !this.fazendo_cartao {
                        this.salvar_cartao(cx);
                    }
                }))
                .into_any_element(),
            acao("cartao-pronto", "icones/check.svg", "Pronto (Esc)", false, true)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sair_do_cartao();
                    cx.notify();
                }))
                .into_any_element(),
        ]
    }

    /// O `canvas` da bolinha, do tamanho da linha cantada: mede onde cada palavra ficou (com a quebra de linha na largura
    /// dela) e a primeira palavra da linha seguinte (no mesmo lugar, para onde ela vai deslizar), e desenha.
    fn desenho_da_bolinha(
        &self,
        linhas: &[letras::Linha],
        k: usize,
        t: f64,
        fonte: f32,
        ap: Aparencia,
        reduzido: bool,
    ) -> impl IntoElement {
        let texto: SharedString = linhas[k].texto.clone().into();
        let trechos = trechos_das_palavras(&texto, &linhas[k].palavras);
        let seguinte = linhas.get(k + 1).filter(|l| !l.texto.trim().is_empty()).map(|l| {
            let primeira = trechos_das_palavras(&l.texto, &l.palavras).into_iter().next();
            let fim = primeira.map_or_else(|| l.texto.find(' ').unwrap_or(l.texto.len()), |(_, _, f)| f);
            (SharedString::from(l.texto.clone()), primeira.map_or(l.t, |(t, _, _)| t), fim)
        });
        let familia = ap.familia;
        let peso = FontWeight(f32::from(ap.peso));
        canvas(
            move |area, window, _| {
                let escala = medidas::escala();
                let tamanho = fonte * escala;
                let altura_da_linha = tamanho * 1.18;
                let run = |len| TextRun {
                    len,
                    font: Font { weight: peso, ..font(familia) },
                    color: branco(1.0),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let medir = |texto: &SharedString| {
                    window
                        .text_system()
                        .shape_text(
                            texto.clone(),
                            gpui::px(tamanho),
                            &[run(texto.len())],
                            Some(area.size.width),
                            Some(2),
                        )
                        .ok()
                        .and_then(|v| v.into_iter().next())
                };
                // O topo das letras: o meio da linha de texto menos metade do tamanho da fonte, com uma folga.
                let topo = |y: f32| y + (altura_da_linha - tamanho) * 0.5 + tamanho * 0.14;
                let palavra = |linha: &gpui::WrappedLine, t: f64, comeco: usize, fim: usize| {
                    let a = linha.position_for_index(comeco, gpui::px(altura_da_linha))?;
                    let b = linha.position_for_index(fim, gpui::px(altura_da_linha)).filter(|b| b.y == a.y);
                    let largura = b.map_or(tamanho * 2.0, |b| f32::from(b.x - a.x).max(tamanho * 0.4));
                    Some(bolinha::Palavra { t, x: f32::from(a.x) + largura / 2.0, y: topo(f32::from(a.y)), largura })
                };
                let medida = medir(&texto)?;
                let palavras: Vec<bolinha::Palavra> =
                    trechos.iter().filter_map(|&(t, c, f)| palavra(&medida, t, c, f)).collect();
                let seguinte = seguinte.as_ref().and_then(|(texto, t, fim)| palavra(&medir(texto)?, *t, 0, *fim));
                let b = bolinha::posicao(&palavras, seguinte.as_ref(), t, reduzido)?;
                Some((b, escala))
            },
            move |area, desenho, window, _| {
                let Some((b, escala)) = desenho else { return };
                let raio = bolinha::RAIO * escala;
                let (w, h) = (2.0 * raio * (1.0 + b.achatado * 0.5), 2.0 * raio * (1.0 - b.achatado));
                // Achatada, ela se apoia embaixo (no ponto onde pousou).
                let centro =
                    point(area.origin.x + gpui::px(b.x), area.origin.y + gpui::px(b.y + (2.0 * raio - h) / 2.0));
                if let Some((r, alfa)) = b.anel {
                    let r = r * escala;
                    let caixa = Bounds::new(
                        point(centro.x - gpui::px(r), centro.y - gpui::px(r)),
                        size(gpui::px(2.0 * r), gpui::px(2.0 * r)),
                    );
                    let mut anel = outline(caixa, branco(alfa), BorderStyle::Solid).corner_radii(gpui::px(r));
                    anel.border_widths = gpui::px(2.0 * escala).into();
                    window.paint_quad(anel);
                }
                let caixa = Bounds::new(
                    point(centro.x - gpui::px(w / 2.0), centro.y - gpui::px(h / 2.0)),
                    size(gpui::px(w), gpui::px(h)),
                );
                window.paint_quad(fill(caixa, branco(0.95)).corner_radii(gpui::px(h.min(w) / 2.0)));
            },
        )
        .absolute()
        .left_0()
        .top_0()
        .size_full()
    }
}

#[cfg(test)]
mod testes {
    use super::escala_que_cabe;

    #[test]
    fn linha_que_cabe_fica_do_tamanho_pedido() {
        assert_eq!(escala_que_cabe(52.0, 2, 0.45, |_| 2), 1.0);
        assert_eq!(escala_que_cabe(52.0, 2, 0.45, |_| 1), 1.0);
    }

    #[test]
    fn linha_longa_encolhe_ate_caber_em_duas() {
        // Um texto de 20 letras largas numa largura de 400: em 52 ele pede 3 linhas.
        let em_linhas = |f: f32| (f * 20.0 / 400.0).ceil() as usize;
        let escala = escala_que_cabe(52.0, 2, 0.45, em_linhas);
        assert!(em_linhas(52.0 * escala) <= 2, "cabe em duas: {escala}");
        assert!((escala - 0.92_f32.powi(4)).abs() < 1e-4, "o primeiro passo que cabe, sem encolher demais: {escala}");
    }

    #[test]
    fn texto_que_nunca_cabe_para_no_piso() {
        assert_eq!(escala_que_cabe(52.0, 2, 0.45, |_| 9), 0.45);
    }
}
