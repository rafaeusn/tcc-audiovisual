//! O editor de sincronia da letra no Player: abrir (só com a música que o Player toca), o teclado, o laço da linha no
//! ritmo, guardar como "Sua edição" e enviar ao LRCLIB (com confirmação). A lógica do editor é `editor_da_letra.rs`; a
//! tela, `ui/editor_da_letra.rs`.

use super::Player;
use crate::editor_da_letra::{Direcao, Editor, Modo};
use crate::letrista::Situacao;
use gpui::{AppContext, Context, KeyDownEvent};
use std::time::{Duration, Instant};

/// Quanto o Esc espera pelo segundo toque para descartar uma edição.
const DESCARTAR: Duration = Duration::from_secs(3);
/// Depois de pular para o começo da linha, o tempo da música demora um pouco a mudar: não pula de novo antes disto.
const ENTRE_PULOS: Duration = Duration::from_millis(600);
/// O passo das setas no ritmo (com Shift, o grande).
const PASSO: f64 = 0.05;
const PASSO_GRANDE: f64 = 0.5;
/// O passo do atraso do toque.
pub(crate) const PASSO_DO_TOQUE: f64 = 0.01;

/// O envio ao LRCLIB: esperando a confirmação ou enviando.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EstadoDoEnvio {
    Confirmar(letras::Publicacao),
    Enviando,
}

impl Player {
    /// A posição da música do Player, em segundos (sem o acerto da letra).
    fn posicao_da_musica(&self) -> Option<f64> {
        self.midia.posicao.map(|p| p.agora(self.midia.tocando))
    }

    /// A chave da letra da música que toca agora.
    fn chave_da_musica(&self) -> Option<String> {
        let faixa = self.midia.faixa.as_ref().filter(|f| !f.titulo.is_empty())?;
        let duracao = self.midia.posicao.map(|p| p.duracao_s).filter(|d| *d > 1.0);
        Some(super::letra::chave_da_letra(&faixa.titulo, &faixa.artista, duracao).0)
    }

    /// Abre o editor da letra da música que o Player toca, na letra em tela cheia.
    pub(crate) fn abrir_editor_da_letra(&mut self, cx: &mut Context<Self>) {
        if !self.modulo_ativo(crate::catalogo::ID_LETRA) {
            self.avisar("Ligue o módulo Letra na Loja para editar a letra");
            return;
        }
        if !self.origem_local || self.local.atual().is_none() {
            self.avisar("Para editar, toque a música pelo Player");
            return;
        }
        let Some(chave) = self.chave_da_musica() else {
            self.avisar("Para editar, toque a música pelo Player");
            return;
        };
        let editor = match &self.letra.situacao {
            Situacao::Achou(l) if self.letra.chave == chave && !l.instrumental => {
                // O acerto que a pessoa fez vai para dentro dos tempos: guardada, a edição volta com o acerto em zero.
                let atraso = f64::from(self.atraso_letra);
                let linhas: Vec<letras::Linha> = l
                    .linhas
                    .iter()
                    .map(|linha| letras::Linha {
                        t: (linha.t - atraso).max(0.0),
                        texto: linha.texto.clone(),
                        palavras: linha
                            .palavras
                            .iter()
                            .map(|p| letras::Palavra { t: (p.t - atraso).max(0.0), letra: p.letra })
                            .collect(),
                    })
                    .collect();
                Editor::da_letra(chave, &linhas, l.sincronizada)
            }
            _ => Editor::da_letra(chave, &[], false),
        };
        self.cartao = None;
        self.editor = Some(editor);
        self.envio = None;
        self.descartar_ate = None;
        self.editor_mostrado.set(None);
        self.letra_cheia = true;
        self.paleta = None;
        self.edicao = false;
        cx.notify();
    }

    /// Fecha o editor (sem guardar).
    pub(crate) fn fechar_editor(&mut self) {
        self.editor = None;
        self.envio = None;
        self.descartar_ate = None;
    }

    /// Esc, Cancelar ou fechar a tela cheia: com mudanças, só no segundo pedido (o primeiro avisa).
    pub(crate) fn pedir_para_fechar_o_editor(&mut self) {
        let Some(e) = self.editor.as_ref() else { return };
        if self.envio == Some(EstadoDoEnvio::Enviando) {
            return;
        }
        if matches!(self.envio, Some(EstadoDoEnvio::Confirmar(_))) {
            self.envio = None;
            return;
        }
        let agora = Instant::now();
        if !e.mudou || self.descartar_ate.is_some_and(|ate| agora < ate) {
            if e.mudou {
                self.avisar("A edição foi descartada");
            }
            self.fechar_editor();
        } else {
            self.descartar_ate = Some(agora + DESCARTAR);
            self.avisar("Aperte Esc de novo para descartar a edição");
        }
    }

    /// Guarda a edição como "Sua edição" da música. `false` (com o aviso do que falta) se a letra não está pronta.
    fn guardar_a_edicao(&mut self) -> bool {
        let Some(e) = self.editor.as_mut() else { return false };
        match e.lrc() {
            Ok(lrc) => {
                self.letrista.guardar_edicao(e.chave.clone(), lrc, e.sincronizada());
                e.mudou = false;
                // Os tempos novos já são os certos.
                self.atraso_letra = 0.0;
                true
            }
            Err(motivo) => {
                self.avisar(motivo);
                false
            }
        }
    }

    /// Guardar: a edição vira a letra da música, e o editor fecha.
    pub(crate) fn guardar_edicao(&mut self) {
        if self.guardar_a_edicao() {
            self.avisar("Letra guardada");
            self.fechar_editor();
        }
    }

    /// O que falta para enviar ao LRCLIB (`None`: dá para enviar).
    pub(crate) fn falta_para_enviar(&self) -> Option<&'static str> {
        let m = self.local.atual()?;
        if m.titulo.trim().is_empty() {
            Some("Falta o nome desta música")
        } else if m.artista.trim().is_empty() {
            Some("Falta o artista desta música")
        } else if m.album.trim().is_empty() {
            Some("Falta o álbum desta música")
        } else if self.duracao_da_musica().is_none() {
            Some("Falta a duração desta música")
        } else {
            None
        }
    }

    fn duracao_da_musica(&self) -> Option<f64> {
        let m = self.local.atual()?;
        self.midia.posicao.map(|p| p.duracao_s).filter(|d| *d > 1.0).or(Some(m.duracao_s).filter(|d| *d > 1.0))
    }

    /// "Enviar ao LRCLIB": guarda a edição e abre a confirmação com o que vai ser enviado.
    pub(crate) fn preparar_envio(&mut self) {
        if let Some(falta) = self.falta_para_enviar() {
            self.avisar(falta);
            return;
        }
        let Some(e) = self.editor.as_ref() else { return };
        let linhas = match e.resultado() {
            Ok(l) => l,
            Err(motivo) => {
                self.avisar(motivo);
                return;
            }
        };
        let sincronizada = e.sincronizada();
        let (Some(m), Some(duracao_s)) = (self.local.atual(), self.duracao_da_musica()) else { return };
        let publicacao = letras::Publicacao {
            titulo: m.titulo.trim().to_string(),
            artista: m.artista.trim().to_string(),
            album: m.album.trim().to_string(),
            duracao_s,
            simples: letras::texto_simples(&linhas),
            // O LRCLIB recebe a letra por linha (sem os tempos das palavras).
            sincronizada: sincronizada.then(|| letras::escrever_lrc(&linhas, false)),
        };
        if self.guardar_a_edicao() {
            self.envio = Some(EstadoDoEnvio::Confirmar(publicacao));
        }
    }

    /// "Enviar" na confirmação: pede o desafio, resolve e publica numa thread.
    pub(crate) fn enviar_ao_lrclib(&mut self, cx: &mut Context<Self>) {
        let Some(EstadoDoEnvio::Confirmar(publicacao)) = self.envio.clone() else { return };
        self.envio = Some(EstadoDoEnvio::Enviando);
        cx.notify();
        let envio = cx.background_spawn(async move { letras::Cliente::novo()?.publicar(&publicacao) });
        cx.spawn(async move |this, cx| {
            let feito = envio.await;
            let _ = this.update(cx, |this, cx| {
                this.envio = None;
                match feito {
                    Ok(()) => {
                        this.avisar("Enviada ao LRCLIB");
                        this.fechar_editor();
                    }
                    Err(e) => {
                        let motivo = match e {
                            nucleo::Erro::Rede(m) => m,
                            outro => outro.to_string(),
                        };
                        log::warn!("envio ao LRCLIB: {motivo}");
                        this.avisar(format!("Não foi enviada: {motivo}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Troca entre o texto e o ritmo. Ao entrar no ritmo, a música vai para 1 s antes da linha (se ela tem tempo).
    pub(crate) fn trocar_modo_do_editor(&mut self, modo: Modo) {
        let Some(e) = self.editor.as_mut() else { return };
        if e.modo == modo {
            return;
        }
        e.modo = modo;
        e.marcado = None;
        if modo == Modo::Ritmo {
            self.ir_a_linha_do_editor();
        }
    }

    /// A música vai para 1 s antes da linha atual do editor (se ela tem tempo).
    pub(crate) fn ir_a_linha_do_editor(&mut self) {
        let Some(t) = self.editor.as_ref().and_then(|e| e.linhas.get(e.atual)).and_then(|l| l.t) else { return };
        self.local.ir((t - 1.0).max(0.0));
        self.pulo_do_editor = Some(Instant::now());
    }

    /// Clique numa linha da lista.
    pub(crate) fn escolher_linha_do_editor(&mut self, i: usize) {
        let Some(e) = self.editor.as_mut() else { return };
        e.ir_para_linha(i);
        if e.modo == Modo::Ritmo {
            self.ir_a_linha_do_editor();
        }
    }

    /// A cada quadro: fecha o editor se a música mudou (ou a tela cheia fechou) e, no ritmo, repete a linha.
    pub(super) fn acompanhar_editor(&mut self) {
        let Some(e) = self.editor.as_ref() else { return };
        let mudou_a_musica = !self.origem_local
            || self.chave_letra.as_deref().is_some_and(|c| c != e.chave)
            || self.local.atual().is_none();
        if mudou_a_musica || !self.letra_cheia {
            if e.mudou {
                self.avisar(if mudou_a_musica {
                    "A edição foi descartada: a música mudou"
                } else {
                    "A edição foi descartada"
                });
            }
            self.fechar_editor();
            return;
        }
        if e.modo != Modo::Ritmo || self.envio.is_some() {
            return;
        }
        let (Some((comeco, fim)), Some(agora)) = (e.laco(), self.posicao_da_musica()) else { return };
        let pode = self.pulo_do_editor.is_none_or(|p| p.elapsed() >= ENTRE_PULOS);
        if agora > fim + 0.1 && pode {
            log::debug!("editor da letra: de {agora:.2} s de volta a {comeco:.2} s");
            self.local.ir(comeco);
            self.pulo_do_editor = Some(Instant::now());
        }
    }

    /// As teclas com o editor aberto. Devolve se tratou (o resto do teclado não vale com ele aberto).
    pub(super) fn tecla_no_editor(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(modo) = self.editor.as_ref().map(|e| e.modo) else { return false };
        let k = &ev.keystroke;
        let ctrl = k.modifiers.control || k.modifiers.platform;
        if self.envio.is_some() {
            match k.key.as_str() {
                "escape" => self.pedir_para_fechar_o_editor(),
                "enter" => self.enviar_ao_lrclib(cx),
                _ => {}
            }
            cx.notify();
            return true;
        }
        if k.key == "escape" {
            match modo {
                Modo::Ritmo => self.trocar_modo_do_editor(Modo::Texto),
                Modo::Texto => self.pedir_para_fechar_o_editor(),
            }
            cx.notify();
            return true;
        }
        if ctrl && k.key == "s" {
            self.guardar_edicao();
            cx.notify();
            return true;
        }
        let agora = self.posicao_da_musica();
        let Some(e) = self.editor.as_mut() else { return false };
        match (modo, k.key.as_str()) {
            (Modo::Texto, "v") if ctrl => {
                if let Some(texto) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    e.escrever(&texto.replace("\r\n", "\n"), false);
                }
            }
            (Modo::Texto, "left") => e.mover(Direcao::Esquerda),
            (Modo::Texto, "right") => e.mover(Direcao::Direita),
            (Modo::Texto, "up") => e.mover(Direcao::Cima),
            (Modo::Texto, "down") => e.mover(Direcao::Baixo),
            (Modo::Texto, "home") => e.mover(Direcao::Inicio),
            (Modo::Texto, "end") => e.mover(Direcao::Fim),
            (Modo::Texto, "backspace") => e.apagar(),
            (Modo::Texto, "delete") => e.apagar_a_frente(),
            (Modo::Texto, "enter") => e.quebrar(),
            (Modo::Ritmo, "space") => {
                if let Some(t) = agora {
                    e.marcar(t);
                }
            }
            (Modo::Ritmo, "enter") => e.aceitar(),
            (Modo::Ritmo, "backspace") => e.desfazer(),
            (Modo::Ritmo, "left" | "right") => {
                let passo = if k.modifiers.shift { PASSO_GRANDE } else { PASSO };
                e.deslocar(if k.key == "left" { -passo } else { passo });
            }
            (Modo::Ritmo, "up" | "down") => {
                let i = if k.key == "up" { e.atual.saturating_sub(1) } else { e.atual + 1 };
                self.escolher_linha_do_editor(i);
            }
            _ => {}
        }
        cx.notify();
        true
    }
}
