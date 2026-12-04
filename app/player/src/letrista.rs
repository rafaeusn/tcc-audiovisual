//! A thread das letras: recebe "a faixa agora é esta" e responde com a letra, do banco local ou das fontes em
//! cadeia (Better Lyrics, Unison, LRCLIB, na ordem e com as que a pessoa escolheu: ver `letras::fontes`).
//!
//! - Só o pedido mais novo interessa: pular várias faixas seguidas vira uma busca só.
//! - O que as fontes respondem fica guardado no banco, com a fonte: a letra para sempre, o "não tem" por um dia.
//!   Falha de rede não guarda nada, e a busca é refeita quando a interface pedir de novo. Uma letra guardada antes
//!   das fontes em cadeia (sem fonte, do LRCLIB) aparece na hora e as outras fontes são perguntadas uma vez: uma
//!   palavra por palavra fica no lugar dela.
//! - O acerto da sincronia de cada música (adiantar ou atrasar) fica guardado e volta junto com a letra.
//! - A tradução (quando a pessoa liga) vem da Unison e fica guardada por música e idioma.
//! - A pessoa também pode procurar à mão (quando a busca automática não acha, ou acha a música errada) e fixar
//!   um dos resultados na faixa que está tocando. A escolha fica guardada como qualquer outra letra.
//! - A interface só lê a última resposta. Nunca espera a rede.

use historico::{Banco, Guardada, LetraGuardada};
use letras::{Achada, Cliente, Fonte, Linha, Pedido, Registro, Respondeu, ler_lrc};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Espera antes de buscar, para juntar pulos rápidos de faixa.
const ASSENTAR: Duration = Duration::from_millis(400);
/// Letra só de texto: limite de linhas mostradas.
const MAXIMO_DE_LINHAS: usize = 3000;

/// Uma letra pronta para a tela.
#[derive(Debug, Default, PartialEq)]
pub struct Letra {
    pub linhas: Vec<Linha>,
    /// As linhas têm tempo. Sem isso, a tela rola a letra na proporção da música.
    pub sincronizada: bool,
    pub instrumental: bool,
    /// De onde veio, para mostrar ("Better Lyrics", "LRCLIB", "escolhida à mão").
    pub fonte: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Situacao {
    #[default]
    Parada,
    Buscando,
    Achou(Arc<Letra>),
    SemLetra,
    /// Não deu para perguntar (sem internet, por exemplo).
    SemRede,
}

/// A última resposta, com a chave da faixa a que ela se refere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resposta {
    pub chave: String,
    pub situacao: Situacao,
    /// O acerto da sincronia guardado para esta música (segundos; positivo adianta a letra).
    pub atraso_s: f32,
    /// Cada fonte ligada, na ordem dos ajustes, e o que ela respondeu nesta faixa (para o menu de fontes).
    pub fontes: Vec<(Fonte, EstadoDaFonte)>,
    /// A pessoa escolheu a fonte desta música (senão, a cadeia escolheu).
    pub escolhida: bool,
    /// Os idiomas das legendas do vídeo (código e nome), quando já foram perguntadas.
    pub legendas: Vec<(String, String)>,
    /// A pessoa editou a letra desta música (a edição fica no menu de fontes).
    pub tem_edicao: bool,
    /// A letra à mostra é a edição da pessoa.
    pub mostrando_edicao: bool,
}

/// O que uma fonte disse da faixa de agora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoDaFonte {
    /// A letra à mostra é dela.
    Mostrando,
    /// Achou (a nota é a de `letras::Achada::nota`: 3 palavra por palavra, 2 por linha, 1 só o texto).
    Achou {
        nota: u8,
        linhas: usize,
    },
    NaoAchou,
    ForaDoAr,
    /// A cadeia parou antes de chegar nela.
    NaoPerguntada,
}

/// Pergunta a uma fonte que só o provedor de um serviço responde (montada pelo Player, que fala com os provedores).
pub type Pergunta = Box<dyn FnOnce() -> nucleo::Resultado<Option<Achada>> + Send>;
pub type Perguntas = Vec<(Fonte, Pergunta)>;

/// As fontes ligadas, na ordem, com o que cada uma respondeu; a `mostrada` aparece como tal.
pub fn estado_das_fontes(
    ordem: &[Fonte],
    respostas: &[(Fonte, Respondeu)],
    mostrada: Option<Fonte>,
) -> Vec<(Fonte, EstadoDaFonte)> {
    ordem
        .iter()
        .map(|&f| {
            let estado = if Some(f) == mostrada {
                EstadoDaFonte::Mostrando
            } else {
                match respostas.iter().rev().find(|(g, _)| *g == f).map(|(_, r)| *r) {
                    Some(Respondeu::Achou { nota, linhas }) => EstadoDaFonte::Achou { nota, linhas },
                    Some(Respondeu::NaoAchou) => EstadoDaFonte::NaoAchou,
                    Some(Respondeu::ForaDoAr) => EstadoDaFonte::ForaDoAr,
                    None => EstadoDaFonte::NaoPerguntada,
                }
            };
            (f, estado)
        })
        .collect()
}

/// O que as fontes responderam para a faixa `chave` (só a de agora fica na memória).
#[derive(Default)]
struct Atuais {
    chave: String,
    achadas: Vec<Achada>,
    respostas: Vec<(Fonte, Respondeu)>,
}

impl Atuais {
    /// A letra que a fonte `f` achou para `chave`, se já respondeu nesta faixa.
    fn achada(&self, chave: &str, f: Fonte) -> Option<Achada> {
        (self.chave == chave).then(|| self.achadas.iter().find(|a| a.fonte == Some(f)).cloned()).flatten()
    }

    /// Anota a resposta de uma fonte perguntada depois da cadeia.
    fn anotar(&mut self, f: Fonte, resultado: &nucleo::Resultado<Option<Achada>>) {
        let r = match resultado {
            Ok(Some(a)) if a.nota() > 0 => Respondeu::Achou { nota: a.nota(), linhas: a.linhas() },
            Ok(_) => Respondeu::NaoAchou,
            Err(_) => Respondeu::ForaDoAr,
        };
        self.respostas.retain(|(g, _)| *g != f);
        self.respostas.push((f, r));
        if let Ok(Some(a)) = resultado {
            self.achadas.retain(|b| b.fonte != Some(f));
            self.achadas.push(a.clone());
        }
    }
}

/// A cadeia, com as fontes da internet pelo `cliente` e as do provedor pelas `perguntas`.
fn cadeia_com(
    cliente: Option<&Cliente>,
    pedido: &Pedido,
    perguntas: Perguntas,
    ordem: &[Fonte],
    preferir_palavra: bool,
) -> nucleo::Resultado<letras::Cadeia> {
    let mut perguntas: std::collections::HashMap<Fonte, Pergunta> = perguntas.into_iter().collect();
    letras::fontes::em_cadeia(
        |f| {
            if f.do_provedor() {
                // Sem pergunta: a faixa não é de um serviço que tenha essa fonte.
                perguntas.remove(&f).map_or(Ok(None), |p| p())
            } else {
                cliente.map_or_else(|| Err(nucleo::Erro::Rede("sem cliente".into())), |c| c.perguntar(f, pedido))
            }
        },
        ordem,
        preferir_palavra,
    )
}

/// Pergunta a uma fonte só (a escolhida no menu).
fn perguntar_uma(
    cliente: Option<&Cliente>,
    pedido: &Pedido,
    f: Fonte,
    perguntas: Perguntas,
) -> nucleo::Resultado<Option<Achada>> {
    if f.do_provedor() {
        return perguntas.into_iter().find(|(g, _)| *g == f).map_or(Ok(None), |(_, p)| p());
    }
    cliente.map_or_else(|| Err(nucleo::Erro::Rede("sem cliente".into())), |c| c.perguntar(f, pedido))
}

/// A letra guardada desta música, como está (para quando uma escolha não achou nada).
fn guardada_agora(banco: Option<&Banco>, chave: &str, agora: i64) -> (Situacao, Option<Fonte>) {
    match banco.map(|b| b.letra(chave, agora)) {
        Some(Ok(Guardada::Letra(g))) => (situacao_de(&g), g.fonte.as_deref().and_then(Fonte::da_chave)),
        Some(Ok(Guardada::SemLetra)) => (Situacao::SemLetra, None),
        _ => (Situacao::SemLetra, None),
    }
}

/// O resultado da última busca feita à mão.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Achados {
    #[default]
    Nenhuma,
    Buscando,
    Prontos(Arc<Vec<Registro>>),
    SemRede,
}

/// Os significados do Genius da música de chave `chave`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Significados {
    pub chave: String,
    pub lista: Arc<Vec<letras::Significado>>,
    /// A resposta chegou (vazia: o Genius não tem a música).
    pub pronto: bool,
    /// O Genius não respondeu (sem rede, fora do ar).
    pub falhou: bool,
}

/// A tradução da letra de uma música.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EstadoDaTraducao {
    pub chave: String,
    pub idioma: String,
    /// A tradução de cada linha, quando chegou.
    pub linhas: Option<Arc<letras::Traducao>>,
    /// Não deu para traduzir (sem internet, serviço fora do ar).
    pub falhou: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Procura {
    /// O texto procurado.
    pub consulta: String,
    pub achados: Achados,
}

enum Recado {
    /// A letra da faixa que está tocando (chave, o que se sabe dela, as perguntas aos provedores).
    Buscar(String, Pedido, Perguntas),
    /// A pessoa escolheu a fonte da letra da faixa `chave` (`None`: automático). `idioma`: o das legendas.
    Escolher { chave: String, fonte: Option<Fonte>, idioma: Option<String>, pedido: Pedido, perguntas: Perguntas },
    /// Busca à mão, pelo texto digitado.
    Procurar(String),
    /// A pessoa escolheu esta letra para a faixa de chave dada.
    Fixar(String, Box<Registro>),
    /// As fontes, na ordem (só as ligadas), e se a palavra por palavra é preferida.
    Configurar(Vec<Fonte>, bool),
    /// O acerto da sincronia da música de chave dada.
    Atraso(String, f32),
    /// Os significados do Genius da música de chave dada.
    Significados(String, Pedido),
    /// Traduzir as linhas da letra da música de chave dada para o idioma.
    Traduzir { chave: String, idioma: String, linhas: Vec<String>, video_id: Option<String> },
    /// A pessoa editou a letra da música de chave dada (em LRC; sem tempos, todas as linhas em zero).
    GuardarEdicao { chave: String, lrc: String, sincronizada: bool },
    /// Voltar à edição guardada da música de chave dada.
    UsarEdicao(String),
}

pub struct Letrista {
    recados: Option<Sender<Recado>>,
    resposta: Arc<Mutex<Resposta>>,
    traducao: Arc<Mutex<EstadoDaTraducao>>,
    significados: Arc<Mutex<Significados>>,
    procura: Arc<Mutex<Procura>>,
    versao: Arc<AtomicU64>,
}

fn trocar<T>(m: &Mutex<T>, valor: T) {
    match m.lock() {
        Ok(mut g) => *g = valor,
        Err(p) => *p.into_inner() = valor,
    }
}

fn ler<T: Clone>(m: &Mutex<T>) -> T {
    match m.lock() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    }
}

/// Junta os recados que chegaram: das buscas automáticas e das buscas à mão só a mais nova de cada tipo vale;
/// as escolhas ("fixar") valem todas. A ordem de chegada é mantida.
fn enxugar(fila: &mut VecDeque<Recado>) {
    let ultima_busca = fila.iter().rposition(|r| matches!(r, Recado::Buscar(..)));
    let ultima_procura = fila.iter().rposition(|r| matches!(r, Recado::Procurar(..)));
    let ultima_traducao = fila.iter().rposition(|r| matches!(r, Recado::Traduzir { .. }));
    let mut i = 0;
    fila.retain(|r| {
        let fica = match r {
            Recado::Buscar(..) => Some(i) == ultima_busca,
            Recado::Procurar(..) => Some(i) == ultima_procura,
            Recado::Traduzir { .. } => Some(i) == ultima_traducao,
            Recado::Fixar(..)
            | Recado::Configurar(..)
            | Recado::Atraso(..)
            | Recado::Escolher { .. }
            | Recado::Significados(..)
            | Recado::GuardarEdicao { .. }
            | Recado::UsarEdicao(..) => true,
        };
        i += 1;
        fica
    });
}

/// Abre a ligação com a rede na primeira vez que ela é necessária.
fn garantir(cliente: &mut Option<Cliente>) {
    if cliente.is_none() {
        *cliente = Cliente::novo().map_err(|e| log::warn!("busca de letras indisponível: {e}")).ok();
    }
}

/// O nome de uma fonte guardada, para mostrar.
fn nome_da_fonte(chave: &str) -> String {
    match chave {
        "manual" => "escolhida à mão".into(),
        EDICAO => "Sua edição".into(),
        c => Fonte::da_chave(c).map_or_else(|| c.to_string(), |f| f.nome().to_string()),
    }
}

/// A chave da edição da pessoa, como fonte guardada e como escolha.
pub const EDICAO: &str = "edicao";

/// A edição da pessoa, como uma letra guardada: a sincronizada é o LRC; a de texto, só as linhas.
fn guardada_da_edicao(lrc: &str, sincronizada: bool) -> LetraGuardada {
    LetraGuardada {
        sincronizada: sincronizada.then(|| lrc.to_string()),
        simples: Some(letras::texto_simples(&ler_lrc(lrc))),
        instrumental: false,
        fonte: Some(EDICAO.into()),
    }
}

fn guardada_da_achada(a: Achada) -> LetraGuardada {
    LetraGuardada {
        sincronizada: a.sincronizada,
        simples: a.simples,
        instrumental: a.instrumental,
        fonte: a.fonte.map(|f| f.chave().to_string()),
    }
}

/// A nota (como a das fontes) de uma letra guardada.
fn nota_da_guardada(g: &LetraGuardada) -> u8 {
    Achada {
        sincronizada: g.sincronizada.clone(),
        simples: g.simples.clone(),
        instrumental: g.instrumental,
        ..Default::default()
    }
    .nota()
}

fn guardada_de(r: Registro) -> LetraGuardada {
    LetraGuardada {
        sincronizada: r.synced_lyrics,
        simples: r.plain_lyrics,
        instrumental: r.instrumental,
        fonte: Some("manual".into()),
    }
}

impl Letrista {
    /// `caminho` é o banco onde as letras ficam guardadas; sem ele, a busca funciona e só não lembra.
    pub fn iniciar(caminho: Option<PathBuf>) -> Self {
        let resposta = Arc::new(Mutex::new(Resposta::default()));
        let procura = Arc::new(Mutex::new(Procura::default()));
        let traducao = Arc::new(Mutex::new(EstadoDaTraducao::default()));
        let versao = Arc::new(AtomicU64::new(0));
        let (recados, chegada) = channel::<Recado>();
        let significados = Arc::new(Mutex::new(Significados::default()));
        let (r, p, v, tr) = (resposta.clone(), procura.clone(), versao.clone(), traducao.clone());
        let sg = significados.clone();
        let criada = std::thread::Builder::new().name("letras".into()).spawn(move || {
            let publicar = |resposta: Resposta| {
                trocar(&r, resposta);
                v.fetch_add(1, Ordering::Release);
            };
            let mut ordem: Vec<Fonte> = Fonte::TODAS.to_vec();
            let mut preferir_palavra = false;
            let publicar_procura = |consulta: &str, achados: Achados| {
                trocar(&p, Procura { consulta: consulta.to_string(), achados });
                v.fetch_add(1, Ordering::Release);
            };
            // O banco e a rede só são abertos no primeiro pedido: quem não usa o módulo Letra não paga por eles.
            let mut banco: Option<Banco> = None;
            let mut cliente: Option<Cliente> = None;
            let mut fila: VecDeque<Recado> = VecDeque::new();
            // O que as fontes responderam para a faixa de agora (para o menu de fontes e para trocar sem rede).
            let mut atuais = Atuais::default();
            loop {
                if fila.is_empty() {
                    match chegada.recv() {
                        Ok(recado) => fila.push_back(recado),
                        Err(_) => return,
                    }
                    // Só a busca automática espera: quem digitou ou escolheu quer a resposta logo.
                    if matches!(fila.front(), Some(Recado::Buscar(..))) {
                        std::thread::sleep(ASSENTAR);
                    }
                }
                fila.extend(chegada.try_iter());
                enxugar(&mut fila);
                let Some(recado) = fila.pop_front() else { continue };

                if banco.is_none() {
                    banco = match caminho.as_deref().map(Banco::abrir).unwrap_or_else(Banco::em_memoria) {
                        Ok(b) => Some(b),
                        Err(e) => {
                            log::warn!("as letras não serão guardadas: {e}");
                            Banco::em_memoria().ok()
                        }
                    };
                }
                let agora = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
                let guardar = |chave: &str, letra: Option<&LetraGuardada>| {
                    if let Some(b) = banco.as_ref()
                        && let Err(e) = b.guardar_letra(chave, letra, agora)
                    {
                        log::debug!("não foi possível guardar a letra: {e}");
                    }
                };
                let guardar_escolha = |chave: &str, fonte: Option<&str>| {
                    if let Some(b) = banco.as_ref()
                        && let Err(e) = b.guardar_escolha_da_letra(chave, fonte)
                    {
                        log::debug!("a escolha da fonte não foi guardada: {e}");
                    }
                };
                let escolha = |chave: &str| banco.as_ref().and_then(|b| b.escolha_da_letra(chave).ok().flatten());
                let tem_edicao =
                    |chave: &str| banco.as_ref().and_then(|b| b.letra_editada(chave).ok().flatten()).is_some();
                let atraso_de = |chave: &str| banco.as_ref().and_then(|b| b.atraso_da_letra(chave).ok()).unwrap_or(0.0);
                // A resposta para a tela, com o estado de cada fonte ligada.
                let resposta = |chave: &str, situacao: Situacao, mostrada: Option<Fonte>, atuais: &Atuais| Resposta {
                    chave: chave.to_string(),
                    situacao,
                    atraso_s: atraso_de(chave),
                    fontes: estado_das_fontes(
                        &ordem,
                        if atuais.chave == chave { &atuais.respostas } else { &[] },
                        mostrada,
                    ),
                    escolhida: escolha(chave).is_some(),
                    legendas: atuais.achada(chave, Fonte::Legendas).map(|a| a.legendas).unwrap_or_default(),
                    tem_edicao: tem_edicao(chave),
                    mostrando_edicao: escolha(chave).as_deref() == Some(EDICAO),
                };
                // Mostra a edição (guardada agora ou de antes): ela vira a letra e a escolha, e o acerto volta a zero
                // (os tempos dela já são os certos).
                let mostrar_edicao = |chave: &str, lrc: &str, sincronizada: bool, atuais: &Atuais| {
                    let guardada = guardada_da_edicao(lrc, sincronizada);
                    guardar(chave, Some(&guardada));
                    guardar_escolha(chave, Some(EDICAO));
                    if let Some(b) = banco.as_ref()
                        && let Err(e) = b.guardar_atraso_da_letra(chave, 0.0)
                    {
                        log::debug!("acerto da letra não zerado: {e}");
                    }
                    publicar(resposta(chave, situacao_de(&guardada), None, atuais));
                };
                match recado {
                    Recado::Configurar(novas, preferir) => {
                        ordem = novas;
                        preferir_palavra = preferir;
                    }
                    Recado::Traduzir { chave, idioma, linhas, video_id } => {
                        let guardada = banco.as_ref().and_then(|b| b.traducao_da_letra(&chave, &idioma).ok().flatten());
                        let estado = match guardada {
                            Some(t) => EstadoDaTraducao { chave, idioma, linhas: Some(Arc::new(t)), falhou: false },
                            None => {
                                garantir(&mut cliente);
                                match cliente.as_ref().map(|c| c.traduzir(&linhas, &idioma, video_id.as_deref())) {
                                    Some(Ok(t)) => {
                                        if let Some(b) = banco.as_ref()
                                            && let Err(e) = b.guardar_traducao_da_letra(&chave, &idioma, &t)
                                        {
                                            log::debug!("tradução não guardada: {e}");
                                        }
                                        EstadoDaTraducao { chave, idioma, linhas: Some(Arc::new(t)), falhou: false }
                                    }
                                    falha => {
                                        if let Some(Err(e)) = falha {
                                            log::debug!("tradução da letra falhou: {e}");
                                        }
                                        EstadoDaTraducao { chave, idioma, linhas: None, falhou: true }
                                    }
                                }
                            }
                        };
                        trocar(&tr, estado);
                        v.fetch_add(1, Ordering::Release);
                    }
                    Recado::Significados(chave, pedido) => {
                        garantir(&mut cliente);
                        let (lista, falhou) = match cliente.as_ref().map(|c| c.significados(&pedido)) {
                            Some(Ok(l)) => (l, false),
                            Some(Err(e)) => {
                                log::debug!("os significados não vieram: {e}");
                                (Vec::new(), true)
                            }
                            None => (Vec::new(), true),
                        };
                        trocar(&sg, Significados { chave, lista: Arc::new(lista), pronto: true, falhou });
                        v.fetch_add(1, Ordering::Release);
                    }
                    Recado::GuardarEdicao { chave, lrc, sincronizada } => {
                        if let Some(b) = banco.as_ref()
                            && let Err(e) = b.guardar_letra_editada(&chave, &lrc, sincronizada)
                        {
                            log::warn!("a letra editada não foi guardada: {e}");
                        }
                        mostrar_edicao(&chave, &lrc, sincronizada, &atuais);
                    }
                    Recado::UsarEdicao(chave) => {
                        if let Some((lrc, sincronizada)) =
                            banco.as_ref().and_then(|b| b.letra_editada(&chave).ok().flatten())
                        {
                            mostrar_edicao(&chave, &lrc, sincronizada, &atuais);
                        }
                    }
                    Recado::Atraso(chave, s) => {
                        if let Some(b) = banco.as_ref()
                            && let Err(e) = b.guardar_atraso_da_letra(&chave, s)
                        {
                            log::debug!("acerto da letra não guardado: {e}");
                        }
                    }
                    Recado::Fixar(chave, registro) => {
                        let guardada = guardada_de(*registro);
                        guardar(&chave, Some(&guardada));
                        publicar(resposta(&chave, situacao_de(&guardada), None, &atuais));
                    }
                    Recado::Procurar(consulta) => {
                        publicar_procura(&consulta, Achados::Buscando);
                        garantir(&mut cliente);
                        let achados = match cliente.as_ref().map(|c| c.procurar(&consulta)) {
                            Some(Ok(lista)) => Achados::Prontos(Arc::new(lista)),
                            Some(Err(e)) => {
                                log::debug!("busca manual de letra falhou: {e}");
                                Achados::SemRede
                            }
                            None => Achados::SemRede,
                        };
                        publicar_procura(&consulta, achados);
                    }
                    Recado::Escolher { chave, fonte: Some(f), idioma, pedido, perguntas } => {
                        // Uma fonte que já respondeu nesta faixa troca na hora; as outras (e outro idioma de legenda)
                        // são perguntadas agora.
                        let ja = if idioma.is_none() { atuais.achada(&chave, f) } else { None };
                        let resultado = match ja {
                            Some(a) => Ok(Some(a)),
                            None => {
                                garantir(&mut cliente);
                                perguntar_uma(cliente.as_ref(), &pedido, f, perguntas)
                            }
                        };
                        if atuais.chave != chave {
                            atuais = Atuais { chave: chave.clone(), ..Atuais::default() };
                        }
                        atuais.anotar(f, &resultado);
                        match resultado {
                            Ok(Some(a)) => {
                                let guardada = guardada_da_achada(a);
                                guardar(&chave, Some(&guardada));
                                guardar_escolha(&chave, Some(f.chave()));
                                publicar(resposta(&chave, situacao_de(&guardada), Some(f), &atuais));
                            }
                            outro => {
                                if let Err(e) = outro {
                                    log::debug!("{} não respondeu: {e}", f.nome());
                                }
                                // A letra de antes continua; só o menu muda.
                                let (situacao, mostrada) = guardada_agora(banco.as_ref(), &chave, agora);
                                publicar(resposta(&chave, situacao, mostrada, &atuais));
                            }
                        }
                    }
                    Recado::Escolher { chave, fonte: None, pedido, perguntas, .. } => {
                        // Automático: a cadeia decide de novo, como numa faixa nova.
                        guardar_escolha(&chave, None);
                        garantir(&mut cliente);
                        let cadeia = cadeia_com(cliente.as_ref(), &pedido, perguntas, &ordem, preferir_palavra);
                        let situacao = match cadeia {
                            Ok(c) => {
                                atuais = Atuais { chave: chave.clone(), achadas: c.achadas, respostas: c.respostas };
                                let guardada = c.melhor.map(guardada_da_achada);
                                guardar(&chave, guardada.as_ref());
                                let mostrada =
                                    guardada.as_ref().and_then(|g| g.fonte.as_deref()).and_then(Fonte::da_chave);
                                (guardada.as_ref().map_or(Situacao::SemLetra, situacao_de), mostrada)
                            }
                            Err(e) => {
                                log::debug!("busca da letra falhou: {e}");
                                (Situacao::SemRede, None)
                            }
                        };
                        publicar(resposta(&chave, situacao.0, situacao.1, &atuais));
                    }
                    Recado::Buscar(chave, pedido, perguntas) => {
                        if atuais.chave != chave {
                            atuais = Atuais { chave: chave.clone(), ..Atuais::default() };
                        }
                        publicar(resposta(&chave, Situacao::Buscando, None, &atuais));
                        // Uma letra de antes das fontes em cadeia: aparece já, e as fontes são perguntadas uma vez.
                        let mut antiga: Option<LetraGuardada> = None;
                        match banco.as_ref().map(|b| b.letra(&chave, agora)) {
                            Some(Ok(Guardada::Letra(guardada))) => {
                                let mostrada = guardada.fonte.as_deref().and_then(Fonte::da_chave);
                                publicar(resposta(&chave, situacao_de(&guardada), mostrada, &atuais));
                                if guardada.fonte.is_some() || guardada.instrumental || nota_da_guardada(&guardada) >= 3
                                {
                                    continue;
                                }
                                antiga = Some(guardada);
                            }
                            Some(Ok(Guardada::SemLetra)) => {
                                publicar(resposta(&chave, Situacao::SemLetra, None, &atuais));
                                continue;
                            }
                            Some(Err(e)) => log::debug!("leitura da letra guardada falhou: {e}"),
                            Some(Ok(Guardada::Nada)) | None => {}
                        }
                        garantir(&mut cliente);
                        let cadeia = cadeia_com(cliente.as_ref(), &pedido, perguntas, &ordem, preferir_palavra);
                        if let Ok(c) = &cadeia {
                            atuais = Atuais {
                                chave: chave.clone(),
                                achadas: c.achadas.clone(),
                                respostas: c.respostas.clone(),
                            };
                        }
                        let achado = cadeia.map(|c| c.melhor);
                        if let Some(velha) = antiga {
                            // Só troca se a nova for melhor; senão a antiga ganha a fonte e não é perguntada de novo.
                            let nova = achado.ok().flatten().map(guardada_da_achada);
                            let fica = match nova {
                                Some(n) if nota_da_guardada(&n) > nota_da_guardada(&velha) => n,
                                _ => LetraGuardada { fonte: Some(Fonte::Lrclib.chave().into()), ..velha },
                            };
                            guardar(&chave, Some(&fica));
                            let mostrada = fica.fonte.as_deref().and_then(Fonte::da_chave);
                            publicar(resposta(&chave, situacao_de(&fica), mostrada, &atuais));
                            continue;
                        }
                        let (situacao, mostrada) = match achado {
                            Ok(achada) => {
                                let guardada = achada.map(guardada_da_achada);
                                guardar(&chave, guardada.as_ref());
                                let mostrada =
                                    guardada.as_ref().and_then(|g| g.fonte.as_deref()).and_then(Fonte::da_chave);
                                (guardada.as_ref().map_or(Situacao::SemLetra, situacao_de), mostrada)
                            }
                            Err(e) => {
                                log::debug!("busca da letra falhou: {e}");
                                (Situacao::SemRede, None)
                            }
                        };
                        publicar(resposta(&chave, situacao, mostrada, &atuais));
                    }
                }
            }
        });
        match criada {
            Ok(_) => Self { recados: Some(recados), resposta, traducao, significados, procura, versao },
            Err(e) => {
                log::warn!("busca de letras desligada: {e}");
                Self { recados: None, resposta, traducao, significados, procura, versao }
            }
        }
    }

    fn mandar(&self, recado: Recado) {
        if let Some(r) = &self.recados {
            let _ = r.send(recado);
        }
    }

    /// Pede a letra de uma faixa. Não espera: o resultado aparece em [`Self::resposta`].
    pub fn pedir(&self, chave: String, pedido: Pedido, perguntas: Perguntas) {
        self.mandar(Recado::Buscar(chave, pedido, perguntas));
    }

    /// Usa a letra da fonte `fonte` (perguntando, se ela ainda não respondeu) na faixa `chave`, e guarda a escolha.
    /// `None` volta ao automático.
    pub fn escolher(
        &self,
        chave: String,
        fonte: Option<Fonte>,
        idioma: Option<String>,
        pedido: Pedido,
        perguntas: Perguntas,
    ) {
        self.mandar(Recado::Escolher { chave, fonte, idioma, pedido, perguntas });
    }

    /// Procura letras pelo texto digitado. O resultado aparece em [`Self::procura`].
    pub fn procurar(&self, consulta: String) {
        self.mandar(Recado::Procurar(consulta));
    }

    /// As fontes a perguntar, na ordem (só as ligadas), e se a palavra por palavra é preferida.
    pub fn configurar(&self, ordem: Vec<Fonte>, preferir_palavra: bool) {
        self.mandar(Recado::Configurar(ordem, preferir_palavra));
    }

    /// Pede a tradução das linhas da letra da música de chave `chave`. O resultado aparece em [`Self::traducao`].
    pub fn traduzir(&self, chave: String, idioma: String, linhas: Vec<String>, video_id: Option<String>) {
        self.mandar(Recado::Traduzir { chave, idioma, linhas, video_id });
    }

    /// Pede os significados do Genius da música de chave `chave`. O resultado aparece em [`Self::significados`].
    pub fn pedir_significados(&self, chave: String, pedido: Pedido) {
        self.mandar(Recado::Significados(chave, pedido));
    }

    pub fn significados(&self) -> Significados {
        ler(&self.significados)
    }

    pub fn traducao(&self) -> EstadoDaTraducao {
        ler(&self.traducao)
    }

    /// Guarda o acerto da sincronia da música de chave `chave`.
    pub fn guardar_atraso(&self, chave: String, atraso_s: f32) {
        self.mandar(Recado::Atraso(chave, atraso_s));
    }

    /// Guarda a letra que a pessoa editou para a música `chave` e a mostra (ela fica escolhida).
    pub fn guardar_edicao(&self, chave: String, lrc: String, sincronizada: bool) {
        self.mandar(Recado::GuardarEdicao { chave, lrc, sincronizada });
    }

    /// Volta a mostrar a edição guardada da música `chave`.
    pub fn usar_edicao(&self, chave: String) {
        self.mandar(Recado::UsarEdicao(chave));
    }

    /// Usa `registro` como a letra da faixa de chave `chave`, e guarda a escolha.
    pub fn fixar(&self, chave: String, registro: Registro) {
        self.mandar(Recado::Fixar(chave, Box::new(registro)));
    }

    pub fn versao(&self) -> u64 {
        self.versao.load(Ordering::Acquire)
    }

    pub fn resposta(&self) -> Resposta {
        ler(&self.resposta)
    }

    pub fn procura(&self) -> Procura {
        ler(&self.procura)
    }
}

/// Transforma o que está guardado na letra que a tela mostra: a sincronizada, se houver; senão, só o texto.
fn situacao_de(guardada: &LetraGuardada) -> Situacao {
    let fonte = guardada.fonte.as_deref().map(nome_da_fonte);
    if let Some(linhas) = guardada.sincronizada.as_deref().map(ler_lrc).filter(|l| !l.is_empty()) {
        return Situacao::Achou(Arc::new(Letra { linhas, sincronizada: true, instrumental: false, fonte }));
    }
    let linhas: Vec<Linha> = guardada
        .simples
        .as_deref()
        .unwrap_or_default()
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .take(MAXIMO_DE_LINHAS)
        .map(|texto| Linha {
            t: 0.0,
            texto: texto.chars().filter(|c| !c.is_control()).take(300).collect(),
            palavras: Vec::new(),
        })
        .collect();
    if !linhas.is_empty() {
        Situacao::Achou(Arc::new(Letra { linhas, sincronizada: false, instrumental: false, fonte }))
    } else if guardada.instrumental {
        Situacao::Achou(Arc::new(Letra { instrumental: true, ..Default::default() }))
    } else {
        Situacao::SemLetra
    }
}

#[cfg(test)]
#[allow(clippy::panic)]
mod testes {
    use super::*;

    #[test]
    fn sincronizada_ganha_do_texto() {
        let g = LetraGuardada {
            sincronizada: Some("[00:02.00]linha um\n[00:04.00]linha dois".into()),
            simples: Some("linha um\nlinha dois".into()),
            instrumental: false,
            fonte: None,
        };
        let Situacao::Achou(letra) = situacao_de(&g) else { panic!("devia achar") };
        assert!(letra.sincronizada);
        assert_eq!(letra.linhas.len(), 2);
        assert_eq!(letra.linhas[1].t, 4.0);
    }

    #[test]
    fn so_texto_e_instrumental() {
        let texto = LetraGuardada { simples: Some("linha um\n\n  linha   dois \n".into()), ..Default::default() };
        let Situacao::Achou(letra) = situacao_de(&texto) else { panic!("devia achar") };
        assert!(!letra.sincronizada);
        assert_eq!(letra.linhas.iter().map(|l| l.texto.as_str()).collect::<Vec<_>>(), ["linha um", "linha dois"]);

        let instrumental = LetraGuardada { instrumental: true, ..Default::default() };
        let Situacao::Achou(letra) = situacao_de(&instrumental) else { panic!("devia achar") };
        assert!(letra.instrumental && letra.linhas.is_empty());

        // Sincronizada que não é LRC de verdade cai para o texto; sem nada, não há letra.
        let quebrada = LetraGuardada { sincronizada: Some("sem tempos".into()), ..Default::default() };
        assert_eq!(situacao_de(&quebrada), Situacao::SemLetra);
        assert_eq!(situacao_de(&LetraGuardada::default()), Situacao::SemLetra);
    }

    #[test]
    fn so_o_recado_mais_novo_de_cada_tipo() {
        let buscar = |c: &str| Recado::Buscar(c.into(), Pedido::default(), Vec::new());
        let fixar = |c: &str| Recado::Fixar(c.into(), Box::default());
        let traduzir =
            |c: &str| Recado::Traduzir { chave: c.into(), idioma: "pt".into(), linhas: Vec::new(), video_id: None };
        let mut fila: VecDeque<Recado> = VecDeque::from([
            buscar("a"),
            Recado::Procurar("um".into()),
            fixar("a"),
            buscar("b"),
            Recado::Procurar("dois".into()),
            traduzir("a"),
            fixar("b"),
            traduzir("b"),
        ]);
        enxugar(&mut fila);
        let resumo: Vec<String> = fila
            .iter()
            .map(|r| match r {
                Recado::Buscar(c, _, _) => format!("buscar {c}"),
                Recado::Escolher { chave, .. } => format!("escolher {chave}"),
                Recado::Procurar(c) => format!("procurar {c}"),
                Recado::Fixar(c, _) => format!("fixar {c}"),
                Recado::Configurar(..) => "configurar".into(),
                Recado::Atraso(c, _) => format!("atraso {c}"),
                Recado::Significados(c, _) => format!("significados {c}"),
                Recado::Traduzir { chave, .. } => format!("traduzir {chave}"),
                Recado::GuardarEdicao { chave, .. } => format!("editar {chave}"),
                Recado::UsarEdicao(c) => format!("usar a edição {c}"),
            })
            .collect();
        assert_eq!(resumo, ["fixar a", "buscar b", "procurar dois", "fixar b", "traduzir b"]);
    }

    #[test]
    fn estado_das_fontes_na_ordem() {
        let ordem = [Fonte::BetterLyrics, Fonte::Unison, Fonte::Spotify, Fonte::Lrclib];
        let respostas = [
            (Fonte::BetterLyrics, letras::Respondeu::NaoAchou),
            (Fonte::Unison, letras::Respondeu::ForaDoAr),
            (Fonte::Spotify, letras::Respondeu::Achou { nota: 2, linhas: 30 }),
        ];
        assert_eq!(
            estado_das_fontes(&ordem, &respostas, Some(Fonte::Spotify)),
            vec![
                (Fonte::BetterLyrics, EstadoDaFonte::NaoAchou),
                (Fonte::Unison, EstadoDaFonte::ForaDoAr),
                (Fonte::Spotify, EstadoDaFonte::Mostrando),
                (Fonte::Lrclib, EstadoDaFonte::NaoPerguntada),
            ]
        );
        // Uma achada que não está à mostra diz como é.
        assert_eq!(
            estado_das_fontes(&ordem[2..3], &respostas, Some(Fonte::Lrclib)),
            vec![(Fonte::Spotify, EstadoDaFonte::Achou { nota: 2, linhas: 30 })]
        );
    }

    /// Espera a thread responder (a versão mudar) e devolve a resposta.
    fn esperar(l: &Letrista, antes: u64) -> Resposta {
        let fim = std::time::Instant::now() + Duration::from_secs(10);
        while l.versao() == antes && std::time::Instant::now() < fim {
            std::thread::sleep(Duration::from_millis(10));
        }
        l.resposta()
    }

    #[test]
    fn edicao_vence_e_volta() {
        let l = Letrista::iniciar(None);
        // Sem fontes ligadas: o automático não vai à rede.
        l.configurar(Vec::new(), false);
        let v = l.versao();
        l.guardar_edicao("m".into(), "[00:01.00]linha de teste\n[00:03.00]outra linha\n".into(), true);
        let r = esperar(&l, v);
        let Situacao::Achou(letra) = &r.situacao else { panic!("devia mostrar a edição: {r:?}") };
        assert_eq!(letra.fonte.as_deref(), Some("Sua edição"));
        assert!(letra.sincronizada && r.tem_edicao && r.mostrando_edicao && r.escolhida);
        assert_eq!(r.atraso_s, 0.0);

        let v = l.versao();
        l.escolher("m".into(), None, None, Pedido::default(), Vec::new());
        let r = esperar(&l, v);
        assert_eq!(r.situacao, Situacao::SemLetra, "o automático não acha nada sem fontes");
        assert!(r.tem_edicao && !r.mostrando_edicao, "a edição continua no menu");

        let v = l.versao();
        l.usar_edicao("m".into());
        let r = esperar(&l, v);
        assert!(r.mostrando_edicao, "volta à edição");
        let Situacao::Achou(letra) = &r.situacao else { panic!("devia mostrar a edição") };
        assert_eq!(letra.linhas.len(), 2);
    }

    #[test]
    fn edicao_de_texto() {
        let g = guardada_da_edicao("[00:00.00]um\n[00:00.00]\n[00:00.00]dois\n", false);
        assert_eq!(g.sincronizada, None);
        assert_eq!(g.simples.as_deref(), Some("um\n\ndois"));
        let Situacao::Achou(letra) = situacao_de(&g) else { panic!("devia achar") };
        assert!(!letra.sincronizada);
        assert_eq!(letra.fonte.as_deref(), Some("Sua edição"));
    }

    #[test]
    fn a_escolha_e_da_chave() {
        let achada = Achada { simples: Some("a".into()), fonte: Some(Fonte::Genius), ..Default::default() };
        let atuais = Atuais { chave: "b".into(), achadas: vec![achada.clone()], respostas: Vec::new() };
        assert_eq!(atuais.achada("b", Fonte::Genius), Some(achada));
        assert_eq!(atuais.achada("a", Fonte::Genius), None, "a escolha feita na faixa A não usa o que veio da B");
        assert_eq!(atuais.achada("b", Fonte::Lrclib), None);
    }
}
