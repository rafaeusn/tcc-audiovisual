//! A letra da faixa: a busca (automática e à mão), o acerto da sincronia e o que a Ilha e o painel leem.

use super::*;

impl Player {
    /// Abre a busca manual de letra, já com o nome da faixa que está tocando.
    pub(crate) fn abrir_busca_de_letra(&mut self) {
        let consulta: String = self
            .midia
            .faixa
            .as_ref()
            .map(|f| {
                let (titulo, artista) = letras::limpar(&f.titulo, &f.artista);
                format!("{titulo} {artista}").trim().chars().take(80).collect()
            })
            .unwrap_or_default();
        if !consulta.is_empty() {
            self.letrista.procurar(consulta.clone());
        }
        self.paleta = Some(Paleta { consulta, selecionado: 0, letra: true });
    }

    /// Procura no LRCLIB o que está digitado na busca de letra.
    pub(crate) fn procurar_letra(&mut self) {
        if let Some(consulta) = self.paleta.as_ref().map(|p| p.consulta.trim().to_string()).filter(|c| !c.is_empty()) {
            self.letrista.procurar(consulta);
        }
    }

    /// Usa o resultado `i` da busca como a letra da faixa que está tocando.
    pub(crate) fn fixar_letra(&mut self, i: usize) {
        let letrista::Achados::Prontos(lista) = &self.procura.achados else { return };
        let (Some(chave), Some(registro)) = (self.chave_letra.clone(), lista.get(i).cloned()) else { return };
        self.letrista.fixar(chave, registro);
        self.paleta = None;
        self.avisar("Letra trocada nesta música");
    }

    /// Adianta (positivo) ou atrasa a letra em relação à música. Fica guardado para esta música.
    pub(crate) fn deslocar_letra(&mut self, segundos: f32) {
        self.atraso_letra = (self.atraso_letra + segundos).clamp(-10.0, 10.0);
        if self.atraso_letra.abs() < 0.01 {
            self.atraso_letra = 0.0;
        }
        if let Some(chave) = self.chave_letra.clone() {
            self.letrista.guardar_atraso(chave, self.atraso_letra);
        }
    }

    /// Pede a tradução da letra da música de agora quando a pessoa ligou "Traduzir a letra" (uma vez por música e
    /// idioma; a thread guarda e devolve a guardada nas próximas).
    fn pedir_traducao(&mut self) {
        if !self.ajustes.letra_traduzir {
            return;
        }
        let Some(chave) = self.chave_letra.clone().filter(|c| *c == self.letra.chave) else { return };
        let letrista::Situacao::Achou(letra) = &self.letra.situacao else { return };
        if letra.linhas.is_empty() {
            return;
        }
        let pedido = (chave.clone(), self.ajustes.letra_idioma.clone());
        if self.traducao_pedida.as_ref() == Some(&pedido) {
            return;
        }
        let linhas: Vec<String> = letra.linhas.iter().map(|l| l.texto.clone()).collect();
        let video_id = self.video_do_youtube_music();
        self.letrista.traduzir(chave, pedido.1.clone(), linhas, video_id);
        self.traducao_pedida = Some(pedido);
    }

    /// O que vai embaixo da linha `k` da letra: as letras latinas e a tradução, quando ligadas e prontas.
    pub(crate) fn extra_da_linha(&self, k: usize, texto: &str) -> Option<String> {
        let mut partes: Vec<String> = Vec::new();
        if self.ajustes.letra_romanizar
            && let Some(r) = letras::romanizar(texto)
        {
            partes.push(r);
        }
        let desta = self.chave_letra.as_deref() == Some(self.traducao.chave.as_str())
            && self.traducao.idioma == self.ajustes.letra_idioma;
        if self.ajustes.letra_traduzir
            && desta
            && let Some(t) = self.traducao.linhas.as_ref().and_then(|l| l.get(k).cloned().flatten())
        {
            partes.push(t);
        }
        (!partes.is_empty()).then(|| partes.join(" / "))
    }

    /// O texto de baixo das linhas perto do instante `t` (as que a tela mostra), por linha.
    pub(crate) fn extras_perto(&self, linhas: &[letras::Linha], t: f64) -> Vec<(usize, String)> {
        if !self.letra_tem_extras() {
            return Vec::new();
        }
        let i = letras::linha_em(linhas, t).unwrap_or(0);
        (i.saturating_sub(3)..(i + 7).min(linhas.len()))
            .filter_map(|k| self.extra_da_linha(k, &linhas[k].texto).map(|e| (k, e)))
            .collect()
    }

    /// Alguma linha vai ter texto embaixo (para a tela dar espaço a ela).
    pub(crate) fn letra_tem_extras(&self) -> bool {
        self.ajustes.letra_traduzir || self.ajustes.letra_romanizar
    }

    /// Sobe (`passo` -1) ou desce (+1) uma fonte de letra na ordem.
    pub(crate) fn mover_fonte_de_letra(&mut self, chave: &str, passo: i32) {
        let fontes = &mut self.ajustes.letra_fontes;
        let Some(i) = fontes.iter().position(|f| f == chave) else { return };
        let j = i as i32 + passo;
        if j < 0 || j as usize >= fontes.len() {
            return;
        }
        fontes.swap(i, j as usize);
        self.salvar();
        self.configurar_letras();
    }

    /// Liga ou desliga uma fonte de letra (a última ligada não desliga).
    pub(crate) fn alternar_fonte_de_letra(&mut self, chave: &str) {
        let desligadas = &mut self.ajustes.letra_fontes_desligadas;
        if let Some(i) = desligadas.iter().position(|f| f == chave) {
            desligadas.remove(i);
        } else if desligadas.len() + 1 < self.ajustes.letra_fontes.len() {
            desligadas.push(chave.to_string());
        } else {
            self.avisar("Pelo menos uma fonte de letra fica ligada");
            return;
        }
        self.salvar();
        self.configurar_letras();
    }

    /// Manda à thread das letras as fontes ligadas, na ordem, e a preferência pela palavra por palavra.
    pub(crate) fn configurar_letras(&self) {
        let ordem: Vec<letras::Fonte> = self
            .ajustes
            .letra_fontes
            .iter()
            .filter(|f| !self.ajustes.letra_fontes_desligadas.contains(f))
            .filter_map(|f| letras::Fonte::da_chave(f))
            .collect();
        self.letrista.configurar(ordem, self.ajustes.letra_palavra_por_palavra);
    }

    /// A letra sincronizada da faixa de agora e o instante da música para ela (já com o ajuste manual), para a
    /// página Letra da Ilha. Sem ela, a frase que a Ilha mostra no lugar.
    pub(crate) fn letra_sincronizada(&self) -> Result<(Arc<letrista::Letra>, f64), &'static str> {
        let desta_faixa = self.chave_letra.as_deref().is_some_and(|c| c == self.letra.chave);
        let letra = match (&self.letra.situacao, desta_faixa) {
            (letrista::Situacao::Achou(l), true) => l.clone(),
            (letrista::Situacao::SemLetra, true) => return Err("Não achei a letra desta música."),
            (letrista::Situacao::SemRede, true) => return Err("Sem conexão para buscar a letra."),
            _ => return Err("Procurando a letra desta música…"),
        };
        if letra.linhas.is_empty() {
            return Err("Faixa instrumental.");
        }
        if !letra.sincronizada {
            return Err("A letra desta música não tem os tempos marcados.");
        }
        let (t, _) = self.tempo_da_letra().ok_or("O app que está tocando não informa a posição da música.")?;
        Ok((letra, t))
    }

    /// Quanto falta para o próximo drop da música local pré-analisada que está tocando.
    pub(crate) fn drop_em_s(&self) -> Option<f32> {
        let tocando = if self.origem_local { self.local.situacao.tocando } else { self.outro.tocando };
        if !tocando {
            return None;
        }
        let analise = self.analise_em_uso()?;
        let t = self.tempo_da_analise()?;
        analise.proximo_drop(t).map(|d| (d - t) as f32)
    }

    /// Posição e duração da música para a letra, já com o ajuste manual. Vazio quando o app de origem não informa.
    pub(crate) fn tempo_da_letra(&self) -> Option<(f64, f64)> {
        let p = self.midia.posicao.filter(|p| p.duracao_s > 1.0)?;
        Some((p.agora(self.midia.tocando) + f64::from(self.atraso_letra), p.duracao_s))
    }

    /// Pede a letra da faixa atual quando o módulo Letra está no painel ou a letra está à vista. Sem o módulo na Loja, nada vai
    /// para a rede.
    pub(super) fn atualizar_letra(&mut self, dt: f32) {
        self.acompanhar_editor();
        // Fechar a tela cheia ou trocar de música encerra a escolha das linhas do cartão.
        if self.cartao.as_ref().is_some_and(|e| !self.letra_cheia || e.chave != self.letra.chave) {
            self.sair_do_cartao();
        }
        let versao = self.letrista.versao();
        if versao != self.versao_letra {
            self.versao_letra = versao;
            let nova = self.letrista.resposta();
            // O acerto guardado para a música chega junto com a letra dela.
            if nova.chave != self.letra.chave && self.chave_letra.as_deref() == Some(nova.chave.as_str()) {
                self.atraso_letra = nova.atraso_s;
            }
            if nova.chave != self.letra.chave {
                self.rolagem_letra.soltar();
            }
            if nova != self.letra {
                self.letra = nova;
                // A letra nova entra do começo, sem rolar a partir da linha da música anterior.
                self.anim.definir_mola(("letra", 0), -1.0);
            }
            self.procura = self.letrista.procura();
            self.traducao = self.letrista.traducao();
            self.significados = self.letrista.significados();
        }
        self.t_letra += dt;
        if self.t_letra < 0.25 {
            return;
        }
        self.t_letra = 0.0;
        let faixa = self.midia.faixa.as_ref().filter(|f| !f.titulo.is_empty());
        // A letra da Ilha também pede: só quando a pessoa abre a letra nela.
        let ligada = (self.ajustes.modulos.contains(&Modulo::Letra)
            || self.letra_pela_ilha
            || self.letra_cheia
            || self.letra_na_aba())
            && self.modulo_ativo(crate::catalogo::ID_LETRA);
        let (Some(faixa), true) = (faixa, ligada) else {
            self.chave_letra = None;
            return;
        };
        let duracao = self.midia.posicao.map(|p| p.duracao_s).filter(|d| *d > 1.0);
        if duracao.is_none() && self.troca_de_faixa.elapsed() < ESPERA_PELA_DURACAO {
            return;
        }
        let (chave, titulo, artista) = chave_da_letra(&faixa.titulo, &faixa.artista, duracao);
        let respondida = self.letra.chave == chave && self.letra.situacao != letrista::Situacao::SemRede;
        let pedida = self
            .letra_pedida
            .as_ref()
            .is_some_and(|(c, quando)| *c == chave && (respondida || quando.elapsed() < NOVA_BUSCA_DA_LETRA));
        if !pedida {
            let pedido = self.pedido_da_letra(titulo, artista, faixa.album.clone(), duracao);
            let perguntas = self.perguntas_da_letra(None);
            self.letrista.pedir(chave.clone(), pedido, perguntas);
            self.letra_pedida = Some((chave.clone(), Instant::now()));
        }
        self.chave_letra = Some(chave);
        self.pedir_traducao();
        if self.ver_significados {
            self.pedir_significados();
        }
    }

    /// A pessoa escolheu a fonte da letra da faixa de agora (`None`: automático; `idioma`: o das legendas).
    pub(crate) fn escolher_fonte_da_letra(&mut self, fonte: Option<letras::Fonte>, idioma: Option<String>) {
        let Some(chave) = self.chave_letra.clone() else { return };
        let Some(faixa) = self.midia.faixa.as_ref() else { return };
        let duracao = self.midia.posicao.map(|p| p.duracao_s).filter(|d| *d > 1.0);
        let (_, titulo, artista) = chave_da_letra(&faixa.titulo, &faixa.artista, duracao);
        let pedido = self.pedido_da_letra(titulo, artista, faixa.album.clone(), duracao);
        let perguntas = self.perguntas_da_letra(idioma.clone());
        self.letrista.escolher(chave, fonte, idioma, pedido, perguntas);
    }

    /// Pede os significados da música de agora (uma vez por música).
    pub(crate) fn pedir_significados(&mut self) {
        let Some(chave) = self.chave_letra.clone() else { return };
        if self.significados_pedidos.as_deref() == Some(chave.as_str()) {
            return;
        }
        let Some(faixa) = self.midia.faixa.as_ref() else { return };
        let duracao = self.midia.posicao.map(|p| p.duracao_s).filter(|d| *d > 1.0);
        let (_, titulo, artista) = chave_da_letra(&faixa.titulo, &faixa.artista, duracao);
        let pedido = self.pedido_da_letra(titulo, artista, faixa.album.clone(), duracao);
        self.letrista.pedir_significados(chave.clone(), pedido);
        self.significados_pedidos = Some(chave);
    }

    /// Os significados da música de agora, na ordem da letra (o trecho e a explicação), quando chegaram; `Err` quando
    /// o Genius não respondeu.
    pub(crate) fn significados_de_agora(&self) -> Option<Result<Vec<letras::Significado>, ()>> {
        let chave = self.chave_letra.as_deref()?;
        if self.significados.chave != chave || !self.significados.pronto {
            return None;
        }
        if self.significados.falhou {
            return Some(Err(()));
        }
        let linhas = match &self.letra.situacao {
            letrista::Situacao::Achou(l) if self.letra.chave == chave => l.linhas.clone(),
            _ => Vec::new(),
        };
        let lista = &self.significados.lista;
        let ordem = crate::significados::em_ordem(&crate::significados::anotar(&linhas, lista));
        Some(Ok(ordem.into_iter().map(|i| lista[i].clone()).collect()))
    }

    /// O menu da fonte da letra, para os rodapés da letra.
    pub(crate) fn alvo_da_fonte_da_letra(&self) -> crate::menu::Alvo {
        crate::menu::Alvo::FonteDaLetra {
            fontes: self.letra.fontes.clone(),
            escolhida: self.letra.escolhida,
            legendas: self.letra.legendas.clone(),
            edicao: self.letra.tem_edicao.then_some(self.letra.mostrando_edicao),
        }
    }

    /// O pedido de letra da faixa de agora: o id do vídeo (faixa do YouTube Music, a Unison acha por ele) e o da faixa
    /// no Spotify (a AMLL acha por ele).
    fn pedido_da_letra(
        &self,
        titulo: String,
        artista: String,
        album: String,
        duracao_s: Option<f64>,
    ) -> letras::Pedido {
        let spotify_id = self.remota_da_letra().filter(|(s, _)| s == "spotify").map(|(_, id)| id);
        letras::Pedido { titulo, artista, album, duracao_s, video_id: self.video_do_youtube_music(), spotify_id }
    }

    /// O serviço e o id da faixa de serviço que o Player toca (as do Modo Escuta ficam de fora).
    fn remota_da_letra(&self) -> Option<(String, String)> {
        let m = self.local.atual().filter(|_| self.origem_local)?;
        let r = m.remota.as_ref()?;
        Some((r.servico.clone(), r.id.clone()))
    }

    /// As perguntas às fontes de letra que só os provedores respondem, para a faixa de agora. `idioma`: o das legendas.
    pub(crate) fn perguntas_da_letra(&self, idioma: Option<String>) -> crate::letrista::Perguntas {
        let Some((servico, id)) = self.remota_da_letra() else { return Vec::new() };
        let par = self.local.atual().and_then(|m| self.local.remoto.par(m));
        let par = par.as_ref().map(|p| (p.servico.as_str(), p.id.as_str()));
        fontes_do_provedor(&servico, &id, par)
            .into_iter()
            .filter_map(|(f, s, i)| Some((f, self.local.remoto.pergunta_de_letra(f, &s, &i, idioma.clone())?)))
            .collect()
    }

    /// O id do vídeo da faixa do YouTube Music que está tocando no Player (a Unison acha a letra e guarda a
    /// tradução por ele).
    fn video_do_youtube_music(&self) -> Option<String> {
        self.local
            .atual()
            .filter(|_| self.origem_local)
            .and_then(|m| m.remota.as_ref())
            .filter(|r| r.servico == "youtube-music")
            .map(|r| r.id.clone())
    }
}

/// A chave da letra de uma música (o título e o artista limpos, a duração), e o título e o artista limpos.
pub(super) fn chave_da_letra(titulo: &str, artista: &str, duracao: Option<f64>) -> (String, String, String) {
    let (titulo, artista) = letras::limpar(titulo, artista);
    (letras::chave(&titulo, &artista, duracao), titulo, artista)
}

/// As fontes de letra que só o provedor de um serviço responde, para a faixa `id` do `servico` (e o `par` dela pelo Match,
/// serviço e id): o Spotify só nas faixas de lá; o YouTube Music e as legendas nas de lá ou com par de lá. A música do
/// computador, as rádios e os podcasts não têm nenhuma.
pub(crate) fn fontes_do_provedor(
    servico: &str,
    id: &str,
    par: Option<(&str, &str)>,
) -> Vec<(letras::Fonte, String, String)> {
    use letras::Fonte;
    let mut v = Vec::new();
    if servico == "spotify" && !id.is_empty() {
        v.push((Fonte::Spotify, servico.to_string(), id.to_string()));
    }
    let do_youtube = if servico == "youtube-music" && !id.is_empty() {
        Some((servico, id))
    } else {
        par.filter(|(s, i)| *s == "youtube-music" && !i.is_empty())
    };
    if let Some((s, i)) = do_youtube {
        v.push((Fonte::YoutubeMusic, s.to_string(), i.to_string()));
        v.push((Fonte::Legendas, s.to_string(), i.to_string()));
    }
    v
}

/// As fontes do cartão: carregadas uma vez, na thread que desenha o primeiro.
static FONTES_DO_CARTAO: std::sync::OnceLock<cartao::Fontes> = std::sync::OnceLock::new();

impl Player {
    /// Abre a letra em tela cheia no modo de escolher as linhas do cartão, com a linha cantada já marcada.
    pub(crate) fn compartilhar_letra(&mut self) {
        let desta_faixa = self.chave_letra.as_deref() == Some(self.letra.chave.as_str());
        let letrista::Situacao::Achou(letra) = &self.letra.situacao else {
            self.avisar("Esta música está sem letra para compartilhar");
            return;
        };
        if !desta_faixa || letra.linhas.iter().all(|l| l.texto.trim().is_empty()) {
            self.avisar("Esta música está sem letra para compartilhar");
            return;
        }
        let atual = match (letra.sincronizada, self.tempo_da_letra()) {
            (true, Some((t, _))) => letras::linha_em(&letra.linhas, t),
            _ => None,
        };
        let mut escolha = crate::cartao_da_letra::Escolha::nova(self.letra.chave.clone());
        if let Some(i) = atual.filter(|&i| !letra.linhas[i].texto.trim().is_empty()) {
            escolha.alternar(i);
        }
        self.cartao = Some(escolha);
        // A letra para onde está: a pessoa escolhe sem a música levar as linhas embora (a rodinha ainda rola).
        self.rolagem_letra.prender(atual.map_or(0.0, |i| i as f32));
        self.letra_cheia = true;
        self.paleta = None;
        self.edicao = false;
    }

    pub(crate) fn sair_do_cartao(&mut self) {
        self.cartao = None;
        self.rolagem_letra.soltar();
    }

    pub(crate) fn alternar_linha_do_cartao(&mut self, i: usize) {
        let Some(escolha) = self.cartao.as_mut() else { return };
        if !escolha.alternar(i) {
            self.avisar(format!("Cabem até {} linhas", crate::cartao_da_letra::MAXIMO_DE_LINHAS));
        }
    }

    /// O que vai no cartão: as linhas escolhidas, a música, o crédito da fonte e a capa.
    fn pedido_do_cartao(&self) -> Option<cartao::Pedido> {
        let escolha = self.cartao.as_ref()?;
        let letrista::Situacao::Achou(letra) = &self.letra.situacao else { return None };
        let linhas = escolha.textos(&letra.linhas);
        let faixa = self.midia.faixa.as_ref()?;
        (!linhas.is_empty()).then(|| cartao::Pedido {
            linhas,
            titulo: faixa.titulo.clone(),
            artista: faixa.artista.clone(),
            credito: format!("Letra: {}", letra.fonte.as_deref().unwrap_or("LRCLIB")),
            capa: self.midia.capa.as_deref().and_then(crate::cartao_da_letra::capa_do_cartao),
            formato: escolha.formato,
        })
    }

    /// "Salvar imagem": a janela de salvar do Windows, na pasta Imagens, com o nome da música.
    pub(crate) fn salvar_cartao(&mut self, cx: &mut Context<Self>) {
        let Some(faixa) = self.midia.faixa.as_ref() else { return };
        let nome = crate::cartao_da_letra::nome_do_arquivo(&faixa.titulo, &faixa.artista);
        // Para testar sem a janela do Windows: `TCCPLAYER_CARTAO_EM=<pasta>` grava direto nela.
        if let Some(pasta) = std::env::var_os("TCCPLAYER_CARTAO_EM") {
            let caminho = std::path::PathBuf::from(pasta).join(nome);
            self.fazer_cartao(crate::cartao_da_letra::AcaoDoCartao::Salvar(caminho), cx);
            return;
        }
        let casa = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default();
        let imagens = casa.join("Pictures");
        let pasta = if imagens.is_dir() { imagens } else { casa };
        let escolha = cx.prompt_for_new_path(&pasta, Some(&nome));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(caminho))) = escolha.await {
                let _ = this.update(cx, |this, cx| {
                    this.fazer_cartao(crate::cartao_da_letra::AcaoDoCartao::Salvar(caminho), cx);
                });
            }
        })
        .detach();
    }

    /// Desenha o cartão numa thread e, pronto, copia a imagem ou grava o arquivo.
    pub(crate) fn fazer_cartao(&mut self, acao: crate::cartao_da_letra::AcaoDoCartao, cx: &mut Context<Self>) {
        use crate::cartao_da_letra::AcaoDoCartao;
        if self.fazendo_cartao {
            return;
        }
        let Some(pedido) = self.pedido_do_cartao() else {
            self.avisar("Clique nas linhas da letra para escolher");
            cx.notify();
            return;
        };
        self.fazendo_cartao = true;
        cx.notify();
        let desenho = cx.background_spawn(async move {
            let fontes = FONTES_DO_CARTAO.get_or_init(|| {
                cartao::Fontes::novas(crate::recursos::fontes().into_iter().map(<[u8]>::to_vec).collect(), true)
            });
            let png = cartao::desenhar(&pedido, fontes)?;
            if let AcaoDoCartao::Salvar(caminho) = &acao {
                std::fs::write(caminho, &png).map_err(|e| format!("não foi possível gravar: {e}"))?;
            }
            Ok::<_, String>((png, acao))
        });
        cx.spawn(async move |this, cx| {
            let feito = desenho.await;
            let _ = this.update(cx, |this, cx| {
                this.fazendo_cartao = false;
                match feito {
                    Ok((png, AcaoDoCartao::Copiar)) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_image(&gpui::Image::from_bytes(
                            gpui::ImageFormat::Png,
                            png,
                        )));
                        this.avisar("Imagem copiada");
                    }
                    Ok((_, AcaoDoCartao::Salvar(caminho))) => {
                        let pasta = caminho
                            .parent()
                            .and_then(|p| p.file_name())
                            .map_or_else(|| caminho.display().to_string(), |p| p.to_string_lossy().into_owned());
                        this.avisar(format!("Imagem salva em {pasta}"));
                    }
                    Err(e) => {
                        log::warn!("cartão da letra: {e}");
                        this.avisar("Não foi possível fazer a imagem");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use letras::Fonte;

    #[test]
    fn fontes_do_provedor_por_servico() {
        let so_fontes = |v: Vec<(Fonte, String, String)>| v.into_iter().map(|(f, _, _)| f).collect::<Vec<_>>();
        assert!(fontes_do_provedor("", "", None).is_empty(), "música do computador");
        assert!(fontes_do_provedor("radios", "r1", None).is_empty());
        assert_eq!(so_fontes(fontes_do_provedor("spotify", "s1", None)), vec![Fonte::Spotify]);
        assert_eq!(
            so_fontes(fontes_do_provedor("youtube-music", "v1", None)),
            vec![Fonte::YoutubeMusic, Fonte::Legendas]
        );
        let com_par = fontes_do_provedor("spotify", "s1", Some(("youtube-music", "v9")));
        assert_eq!(so_fontes(com_par.clone()), vec![Fonte::Spotify, Fonte::YoutubeMusic, Fonte::Legendas]);
        assert_eq!((com_par[1].1.as_str(), com_par[1].2.as_str()), ("youtube-music", "v9"), "pergunta ao do par");
        assert_eq!((com_par[0].1.as_str(), com_par[0].2.as_str()), ("spotify", "s1"));
    }
}
