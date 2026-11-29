//! Tocar por endereço: a música vem da internet (o endereço que um provedor entregou), aos pedaços.
//!
//! Uma thread baixa a música em pedaços de [`PEDACO`] bytes, em sequência, desde que o leitor é aberto; o
//! decodificador lê dos pedaços já baixados e, se pula para um ponto que ainda não chegou, a thread recomeça o
//! download dali (com `Range`, quando o servidor aceita). Os pedaços ficam na memória enquanto a música está
//! aberta, então voltar é instantâneo. Uma queda de conexão no meio é retomada do pedaço que faltava.
//!
//! O download é um só por faixa no processo: o tocador e a pré-análise da mesma faixa leem dos mesmos pedaços (cada
//! um na sua posição; quem toca tem prioridade), e a faixa largada fica na memória por [`GUARDA`] (até [`GUARDADAS`]
//! faixas), para a pré-análise da seguinte servir depois ao tocador. Nada vai para o disco.
//!
//! Uma transmissão ao vivo ([`Endereco::ao_vivo`], uma rádio) não tem fim: os pedaços que ficaram para trás de quem lê
//! saem (ficam uns [`GUARDA_AO_VIVO`]), uma conexão que fecha é reaberta e a transmissão continua de onde estiver, e
//! uma rádio largada não é guardada (reabrir tocaria o que já passou).

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// O tamanho de cada pedaço baixado.
pub const PEDACO: u64 = 64 * 1024;
/// Quanto o decodificador espera um pedaço antes de desistir (sem internet, por exemplo).
const ESPERA_MAXIMA: Duration = Duration::from_secs(30);
/// Quantas vezes seguidas a thread tenta retomar uma conexão que caiu.
const TENTATIVAS: u32 = 3;
/// Um pedido para mais longe que isto à frente do download recomeça o download no ponto pedido.
const SALTO: u64 = 8;
/// Por quanto tempo os pedaços de uma faixa que ninguém mais lê ficam na memória.
const GUARDA: Duration = Duration::from_secs(5 * 60);
/// Quantas faixas largadas ficam guardadas ao mesmo tempo.
const GUARDADAS: usize = 3;
/// Numa transmissão ao vivo, quantos pedaços ficam para trás de quem lê (2 MB).
const GUARDA_AO_VIVO: u64 = 32;
/// Numa transmissão ao vivo, o máximo de pedaços na memória, mesmo com um leitor parado (16 MB).
const MAXIMO_AO_VIVO: usize = 256;

/// Um endereço de áudio, com os cabeçalhos que o serviço exige e, se o provedor disse, o formato.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Endereco {
    pub url: String,
    pub cabecalhos: Vec<(String, String)>,
    pub formato: Option<String>,
    /// O áudio em pedaços (um HLS sem cifra): o endereço e o tamanho de cada parte, em ordem. Vazio, vale `url`.
    pub partes: Vec<(String, u64)>,
    /// A duração que o provedor informou (em milissegundos), para quando o arquivo não diz (o MP4 em pedaços).
    pub duracao_ms: Option<u64>,
    /// Uma transmissão ao vivo (uma rádio): sem fim, sem pular.
    pub ao_vivo: bool,
}

impl Endereco {
    pub fn novo(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            cabecalhos: Vec::new(),
            formato: None,
            partes: Vec::new(),
            duracao_ms: None,
            ao_vivo: false,
        }
    }

    /// A extensão do formato: a que o provedor deu ou a do fim do endereço (`.../faixa.mp3?x=1` → `mp3`).
    pub fn extensao(&self) -> Option<String> {
        if let Some(f) = self.formato.as_deref().filter(|f| !f.is_empty()) {
            return Some(f.trim_start_matches('.').to_ascii_lowercase());
        }
        let caminho = self.url.split(['?', '#']).next().unwrap_or("");
        let ultimo = caminho.rsplit('/').next().unwrap_or("");
        let (_, ext) = ultimo.rsplit_once('.')?;
        (!ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
            .then(|| ext.to_ascii_lowercase())
    }

    /// O endereço sem a parte depois do `?` (que costuma levar assinaturas e chaves): é o que vai para o registro.
    pub fn para_registro(&self) -> &str {
        self.url.split('?').next().unwrap_or(&self.url)
    }
}

#[derive(Default)]
struct Estado {
    /// O tamanho total, quando o servidor diz (ou quando o download chega ao fim).
    tamanho: Option<u64>,
    blocos: HashMap<u64, Vec<u8>>,
    /// O pedaço que cada leitor está esperando e se ele tem pressa (o tocador tem; a pré-análise, não).
    querem: HashMap<u64, (u64, bool)>,
    erro: Option<String>,
    /// A thread que baixa é desta geração: muda quando ninguém mais lê (a thread para) ou quando outra a substitui.
    geracao: u64,
    /// Há uma thread da geração de agora baixando.
    baixando: bool,
    aceita_faixas: bool,
    /// Quantos leitores estão abertos neste download.
    leitores: usize,
    /// Quando o último leitor saiu (os pedaços ficam guardados por [`GUARDA`]).
    largado_em: Option<Instant>,
    /// Uma transmissão ao vivo: os pedaços para trás saem e a conexão que fecha é reaberta.
    ao_vivo: bool,
    /// O pedaço que cada leitor leu por último (no ao vivo, o que ficou para trás de todos sai).
    lidos: HashMap<u64, u64>,
}

type Compartilhado = Arc<(Mutex<Estado>, Condvar)>;

fn travar(m: &Mutex<Estado>) -> MutexGuard<'_, Estado> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Os downloads deste processo, pelo endereço (com os cabeçalhos): o tocador e a pré-análise da mesma faixa leem do
/// mesmo download, e a faixa largada fica guardada um tempo (a pré-análise da seguinte serve depois ao tocador).
type Registro = HashMap<(String, Vec<(String, String)>), Compartilhado>;

fn registro() -> MutexGuard<'static, Registro> {
    static REGISTRO: OnceLock<Mutex<Registro>> = OnceLock::new();
    REGISTRO.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Solta as faixas largadas há mais de [`GUARDA`] e, passando de [`GUARDADAS`], as largadas há mais tempo.
fn limpar(reg: &mut Registro, agora: Instant) {
    reg.retain(|_, c| {
        let st = travar(&c.0);
        // Uma rádio largada não fica: reabri-la tocaria o que já passou.
        st.largado_em.is_none_or(|em| !st.ao_vivo && agora.duration_since(em) < GUARDA)
    });
    let mut largadas: Vec<_> =
        reg.iter().filter_map(|(k, c)| travar(&c.0).largado_em.map(|em| (em, k.clone()))).collect();
    if largadas.len() > GUARDADAS {
        largadas.sort_by_key(|(em, _)| *em);
        for (_, k) in largadas.iter().take(largadas.len() - GUARDADAS) {
            reg.remove(k);
        }
    }
}

/// Lê uma música da internet como se fosse um arquivo (lê e pula para qualquer ponto).
pub struct LeitorHttp {
    comp: Compartilhado,
    pos: u64,
    id: u64,
    pressa: bool,
}

fn agente() -> io::Result<ureq::Agent> {
    let tls = native_tls::TlsConnector::new().map_err(io::Error::other)?;
    Ok(ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .tls_connector(Arc::new(tls))
        .build())
}

/// Uma resposta aberta: o corpo, de que byte ele começa e o que o servidor disse do tamanho e das faixas.
struct Aberta {
    corpo: Box<dyn Read + Send + Sync>,
    comeca_em: u64,
    tamanho: Option<u64>,
    aceita_faixas: bool,
}

fn pedir(agente: &ureq::Agent, e: &Endereco, de: u64) -> io::Result<Aberta> {
    if !e.partes.is_empty() {
        return pedir_partes(agente, e, de);
    }
    let mut pedido = agente.get(&e.url);
    // Uma rádio não tem faixas para pedir (e há servidor que recusa o pedido com elas).
    if !e.ao_vivo {
        pedido = pedido.set("Range", &format!("bytes={de}-"));
    }
    for (nome, valor) in &e.cabecalhos {
        pedido = pedido.set(nome, valor);
    }
    let resposta = match pedido.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(codigo, _)) => {
            return Err(io::Error::other(format!("o servidor respondeu {codigo} para {}", e.para_registro())));
        }
        Err(erro) => return Err(io::Error::other(erro.to_string())),
    };
    if resposta.status() == 206 {
        // Content-Range: bytes 100-999/1000
        let total = resposta
            .header("Content-Range")
            .and_then(|v| v.rsplit('/').next())
            .and_then(|t| t.trim().parse::<u64>().ok());
        let comeca = resposta
            .header("Content-Range")
            .and_then(|v| v.trim().strip_prefix("bytes "))
            .and_then(|v| v.split('-').next())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(de);
        Ok(Aberta { corpo: Box::new(resposta.into_reader()), comeca_em: comeca, tamanho: total, aceita_faixas: true })
    } else {
        // 200: o servidor ignorou o pedido de faixa e manda tudo desde o começo.
        let aceita = resposta.header("Accept-Ranges").is_some_and(|v| v.eq_ignore_ascii_case("bytes"));
        let total = resposta.header("Content-Length").and_then(|v| v.trim().parse::<u64>().ok());
        Ok(Aberta { corpo: Box::new(resposta.into_reader()), comeca_em: 0, tamanho: total, aceita_faixas: aceita })
    }
}

/// Em que parte cai o byte `de` e quanto dentro dela (passado o fim, a última, no fim dela).
fn parte_de(partes: &[(String, u64)], de: u64) -> (usize, u64) {
    let mut comeco = 0u64;
    for (i, (_, tamanho)) in partes.iter().enumerate() {
        if de < comeco + tamanho {
            return (i, de - comeco);
        }
        comeco += tamanho;
    }
    (partes.len().saturating_sub(1), partes.last().map_or(0, |p| p.1))
}

/// Abre a parte `i` a partir de `dentro` bytes. O corpo tem exatamente o que falta dela.
fn abrir_parte(agente: &ureq::Agent, e: &Endereco, i: usize, dentro: u64) -> io::Result<Box<dyn Read + Send + Sync>> {
    let Some((url, tamanho)) = e.partes.get(i) else { return Ok(Box::new(io::empty())) };
    let falta = tamanho.saturating_sub(dentro);
    if falta == 0 {
        return Ok(Box::new(io::empty()));
    }
    let mut pedido = agente.get(url);
    if dentro > 0 {
        pedido = pedido.set("Range", &format!("bytes={dentro}-"));
    }
    for (nome, valor) in &e.cabecalhos {
        pedido = pedido.set(nome, valor);
    }
    let resposta = match pedido.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(codigo, _)) => {
            return Err(io::Error::other(format!(
                "o servidor respondeu {codigo} para a parte {i} de {}",
                e.para_registro()
            )));
        }
        Err(erro) => return Err(io::Error::other(erro.to_string())),
    };
    let ignorou_a_faixa = resposta.status() != 206 && dentro > 0;
    let mut corpo = resposta.into_reader();
    if ignorou_a_faixa {
        // O servidor mandou a parte inteira: pula o que já se tem.
        io::copy(&mut (&mut corpo).take(dentro), &mut io::sink())?;
    }
    Ok(Box::new(corpo.take(falta)))
}

/// As partes uma depois da outra, como um corpo só: quando uma acaba, a seguinte é aberta.
struct Encadeado {
    agente: ureq::Agent,
    endereco: Endereco,
    parte: usize,
    atual: Box<dyn Read + Send + Sync>,
}

impl Read for Encadeado {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let n = self.atual.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            self.parte += 1;
            if self.parte >= self.endereco.partes.len() {
                return Ok(0);
            }
            self.atual = abrir_parte(&self.agente, &self.endereco, self.parte, 0)?;
        }
    }
}

/// Um endereço em partes: o tamanho é a soma, e pular para qualquer byte é abrir a parte dele com `Range`.
fn pedir_partes(agente: &ureq::Agent, e: &Endereco, de: u64) -> io::Result<Aberta> {
    let total: u64 = e.partes.iter().map(|p| p.1).sum();
    let (parte, dentro) = parte_de(&e.partes, de);
    let atual = abrir_parte(agente, e, parte, dentro)?;
    let corpo = Encadeado { agente: agente.clone(), endereco: e.clone(), parte, atual };
    Ok(Aberta { corpo: Box::new(corpo), comeca_em: de.min(total), tamanho: Some(total), aceita_faixas: true })
}

/// Baixa de uma vez um arquivo pequeno (a capa de uma faixa), até `limite` bytes.
pub fn baixar_pequeno(url: &str, limite: u64) -> io::Result<Vec<u8>> {
    let resposta = match agente()?.get(url).call() {
        Ok(r) => r,
        Err(e) => return Err(io::Error::other(e.to_string())),
    };
    let mut v = Vec::new();
    resposta.into_reader().take(limite).read_to_end(&mut v)?;
    Ok(v)
}

/// O download inteiro já está na memória.
fn completo(st: &Estado) -> bool {
    st.tamanho.is_some() && proximo_que_falta(st, 0).is_none()
}

/// Põe uma thread nova para baixar (a de antes, se ainda roda, para na próxima volta).
fn iniciar_download(comp: &Compartilhado, agente: ureq::Agent, e: &Endereco, aberta: Aberta) -> io::Result<()> {
    let geracao = {
        let mut st = travar(&comp.0);
        st.geracao += 1;
        st.baixando = true;
        st.erro = None;
        // Ao vivo não há tamanho, mesmo que o servidor mande um (seria o fim da transmissão).
        if st.tamanho.is_none() && !e.ao_vivo {
            st.tamanho = aberta.tamanho;
        }
        st.aceita_faixas = aberta.aceita_faixas && !e.ao_vivo;
        st.ao_vivo = e.ao_vivo;
        st.geracao
    };
    let (c, e) = (comp.clone(), e.clone());
    std::thread::Builder::new().name("tocador-rede".into()).spawn(move || baixar(&agente, &e, aberta, &c, geracao))?;
    Ok(())
}

static PROXIMO_ID: AtomicU64 = AtomicU64::new(1);

impl LeitorHttp {
    /// Abre o endereço para tocar (a primeira resposta chega antes de voltar) e começa a baixar em segundo plano. Se
    /// a mesma faixa já está sendo baixada (ou foi há pouco), lê do mesmo download.
    pub fn abrir(e: &Endereco) -> io::Result<Self> {
        Self::abrir_com(e, true)
    }

    /// Como [`abrir`](Self::abrir), mas sem pressa (a pré-análise): quando dois leitores esperam pedaços em lugares
    /// diferentes, o download vai primeiro aonde o tocador está.
    pub fn abrir_sem_pressa(e: &Endereco) -> io::Result<Self> {
        Self::abrir_com(e, false)
    }

    fn abrir_com(e: &Endereco, pressa: bool) -> io::Result<Self> {
        let chave = (e.url.clone(), e.cabecalhos.clone());
        let existente = {
            let mut reg = registro();
            limpar(&mut reg, Instant::now());
            reg.get(&chave).cloned()
        };
        let id = PROXIMO_ID.fetch_add(1, Ordering::Relaxed);
        if let Some(comp) = existente {
            // Entra no download que já existe; se ele parou (todos tinham saído, ou deu erro), retoma do que falta.
            let retomar_de = {
                let mut st = travar(&comp.0);
                st.leitores += 1;
                st.largado_em = None;
                let parado = !st.baixando || st.erro.is_some();
                (parado && !completo(&st)).then(|| {
                    let de = if st.aceita_faixas { proximo_que_falta(&st, 0).unwrap_or(0) } else { 0 };
                    de * PEDACO
                })
            };
            // No ao vivo, quem chega começa pelo pedaço mais antigo que ainda está na memória.
            let pos = {
                let st = travar(&comp.0);
                if st.ao_vivo { st.blocos.keys().min().copied().unwrap_or(0) * PEDACO } else { 0 }
            };
            let leitor = Self { comp: comp.clone(), pos, id, pressa };
            log::debug!("{}: lido do download que já existia", e.para_registro());
            if let Some(de) = retomar_de {
                let agente = agente()?;
                iniciar_download(&comp, agente.clone(), e, pedir(&agente, e, de)?)?;
            }
            return Ok(leitor);
        }
        let agente = agente()?;
        let aberta = pedir(&agente, e, 0)?;
        let comp: Compartilhado = Arc::new((Mutex::new(Estado { leitores: 1, ..Default::default() }), Condvar::new()));
        // Outro leitor pode ter aberto a mesma faixa enquanto a resposta vinha: fica o primeiro.
        let comp = {
            let mut reg = registro();
            match reg.get(&chave).cloned() {
                Some(outro) => {
                    let mut st = travar(&outro.0);
                    st.leitores += 1;
                    st.largado_em = None;
                    drop(st);
                    return Ok(Self { comp: outro, pos: 0, id, pressa });
                }
                None => {
                    reg.insert(chave, comp.clone());
                    comp
                }
            }
        };
        iniciar_download(&comp, agente, e, aberta)?;
        Ok(Self { comp, pos: 0, id, pressa })
    }

    /// O tamanho total em bytes, se já se sabe.
    pub fn tamanho(&self) -> Option<u64> {
        travar(&self.comp.0).tamanho
    }
}

/// Ao vivo: solta os pedaços que ficaram para trás de todos os leitores (menos os últimos [`GUARDA_AO_VIVO`]) e,
/// passando de [`MAXIMO_AO_VIVO`], os mais antigos.
fn soltar_o_passado(st: &mut Estado) {
    if let Some(minimo) = st.lidos.values().min().copied() {
        let corte = minimo.saturating_sub(GUARDA_AO_VIVO);
        st.blocos.retain(|i, _| *i >= corte);
    }
    if st.blocos.len() > MAXIMO_AO_VIVO {
        let mut indices: Vec<u64> = st.blocos.keys().copied().collect();
        indices.sort_unstable();
        for i in &indices[..indices.len() - MAXIMO_AO_VIVO] {
            st.blocos.remove(i);
        }
    }
}

/// O primeiro pedaço que falta a partir de `de` (até o fim, quando o tamanho é conhecido).
fn proximo_que_falta(st: &Estado, de: u64) -> Option<u64> {
    let total = st.tamanho?.div_ceil(PEDACO);
    (de..total).find(|i| !st.blocos.contains_key(i))
}

/// O pedaço que a thread deve buscar agora, entre os que os leitores esperam e ainda não chegaram: o de quem tem
/// pressa primeiro e, entre iguais, o mais perto do começo.
fn escolher_quero(querem: &HashMap<u64, (u64, bool)>, blocos: &HashMap<u64, Vec<u8>>) -> Option<u64> {
    querem.values().filter(|(b, _)| !blocos.contains_key(b)).min_by_key(|(b, pressa)| (!pressa, *b)).map(|(b, _)| *b)
}

/// A thread que baixa: enche um pedaço por vez e decide de onde continuar. Para quando a geração muda.
fn baixar(agente: &ureq::Agent, e: &Endereco, primeira: Aberta, comp: &Compartilhado, geracao: u64) {
    let (m, cv) = &**comp;
    let mut corpo = primeira.corpo;
    let mut bloco = primeira.comeca_em / PEDACO;
    let mut falhas = 0u32;
    let mut ultimo_erro: Option<String> = None;
    loop {
        let mut buf = Vec::with_capacity(PEDACO as usize);
        let lido = (&mut corpo).take(PEDACO).read_to_end(&mut buf);
        let mut st = travar(m);
        if st.geracao != geracao {
            return;
        }
        let fim_da_resposta = lido.is_err() || (buf.len() as u64) < PEDACO;
        // Ao vivo, nada acaba: a conexão que fechou é reaberta.
        let chegou_ao_fim = !st.ao_vivo
            && match st.tamanho {
                Some(t) => bloco * PEDACO + buf.len() as u64 >= t,
                None => lido.is_ok() && (buf.len() as u64) < PEDACO,
            };
        // Um pedaço curto só vale quando é o último; no meio, a conexão caiu e ele é baixado de novo.
        let pedaco_bom = !buf.is_empty() && (!fim_da_resposta || chegou_ao_fim);
        if pedaco_bom {
            st.blocos.entry(bloco).or_insert(buf);
            falhas = 0;
        }
        if chegou_ao_fim && st.tamanho.is_none() {
            st.tamanho = Some(bloco * PEDACO + st.blocos.get(&bloco).map_or(0, |b| b.len() as u64));
        }
        if st.ao_vivo {
            soltar_o_passado(&mut st);
        }
        cv.notify_all();

        if st.ao_vivo {
            if !fim_da_resposta {
                bloco += 1;
                continue;
            }
            // A conexão fechou (ou caiu): reabre e segue enchendo do mesmo pedaço (o que veio pela metade se perde,
            // e o decodificador se reencontra no próximo quadro de áudio).
            drop(st);
            match pedir(agente, e, 0) {
                Ok(nova) => corpo = nova.corpo,
                Err(err) => {
                    falhas += 1;
                    if falhas > TENTATIVAS {
                        let mut st = travar(m);
                        st.erro = Some(format!("a rádio parou de transmitir: {err}"));
                        st.baixando = false;
                        cv.notify_all();
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(500 * u64::from(falhas)));
                    corpo = Box::new(io::empty());
                }
            }
            continue;
        }

        // De onde continuar: o pedaço que um leitor espera (se está longe), o próximo que falta ou, sem nada
        // faltando, esperar um pedido.
        // Sem faixas (o servidor só manda do começo), não dá para pular: o download segue em sequência.
        let aceita = st.aceita_faixas;
        let quero = escolher_quero(&st.querem, &st.blocos);
        let seguinte = if pedaco_bom && !fim_da_resposta { bloco + 1 } else { bloco };
        let recomecar = if aceita && !fim_da_resposta && quero.is_some_and(|q| q < seguinte || q > seguinte + SALTO) {
            quero
        } else if fim_da_resposta || (aceita && st.blocos.contains_key(&seguinte)) {
            if fim_da_resposta && !pedaco_bom && !chegou_ao_fim {
                falhas += 1;
                if let Err(err) = &lido {
                    ultimo_erro = Some(format!("a conexão caiu: {err}"));
                }
                if falhas > TENTATIVAS {
                    st.erro = Some(ultimo_erro.take().unwrap_or_else(|| "o servidor parou de mandar a música".into()));
                    st.baixando = false;
                    cv.notify_all();
                    return;
                }
            }
            match quero.or_else(|| proximo_que_falta(&st, seguinte)).or_else(|| proximo_que_falta(&st, 0)) {
                Some(q) => Some(q),
                None if st.tamanho.is_some() => {
                    // Tudo baixado: espera um pedido (que só vem se algo sumir) ou o fim.
                    loop {
                        if st.geracao != geracao {
                            return;
                        }
                        if let Some(q) = escolher_quero(&st.querem, &st.blocos) {
                            break Some(q);
                        }
                        st = cv.wait_timeout(st, Duration::from_secs(1)).unwrap_or_else(PoisonError::into_inner).0;
                    }
                }
                None => None,
            }
        } else {
            None
        };
        match recomecar {
            None => bloco = seguinte,
            Some(q) => {
                drop(st);
                // Sem faixas, só dá para recomeçar do começo (os pedaços já baixados ficam).
                let de = if aceita { q * PEDACO } else { 0 };
                match pedir(agente, e, de) {
                    Ok(nova) => {
                        if nova.comeca_em != de {
                            travar(m).aceita_faixas = false;
                        }
                        bloco = nova.comeca_em / PEDACO;
                        corpo = nova.corpo;
                    }
                    Err(err) => {
                        // Tenta de novo no próximo giro, do mesmo ponto (a resposta vazia conta como uma falha).
                        ultimo_erro = Some(err.to_string());
                        std::thread::sleep(Duration::from_millis(300 * u64::from(falhas + 1)));
                        corpo = Box::new(io::empty());
                        bloco = if aceita { q } else { 0 };
                    }
                }
            }
        }
    }
}

impl Read for LeitorHttp {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let (m, cv) = &*self.comp;
        let mut st = travar(m);
        let comeco = Instant::now();
        loop {
            if st.tamanho.is_some_and(|t| self.pos >= t) {
                return Ok(0);
            }
            let indice = self.pos / PEDACO;
            let dentro = (self.pos % PEDACO) as usize;
            if let Some(b) = st.blocos.get(&indice) {
                if dentro >= b.len() {
                    return Ok(0);
                }
                let n = (b.len() - dentro).min(buf.len());
                buf[..n].copy_from_slice(&b[dentro..dentro + n]);
                self.pos += n as u64;
                if st.querem.get(&self.id).is_some_and(|(q, _)| *q == indice) {
                    st.querem.remove(&self.id);
                }
                st.lidos.insert(self.id, indice);
                return Ok(n);
            }
            if let Some(e) = &st.erro {
                return Err(io::Error::other(e.clone()));
            }
            if comeco.elapsed() > ESPERA_MAXIMA {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "a música parou de chegar"));
            }
            st.querem.insert(self.id, (indice, self.pressa));
            cv.notify_all();
            st = cv.wait_timeout(st, Duration::from_millis(500)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl Seek for LeitorHttp {
    fn seek(&mut self, de: SeekFrom) -> io::Result<u64> {
        let (m, cv) = &*self.comp;
        let mut st = travar(m);
        let novo = match de {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
            SeekFrom::End(d) => match st.tamanho {
                Some(t) => i128::from(t) + i128::from(d),
                None => return Err(io::Error::new(io::ErrorKind::Unsupported, "o tamanho ainda não é conhecido")),
            },
        };
        let novo = u64::try_from(novo).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "antes do começo"))?;
        self.pos = novo;
        // Já avisa a thread: o download vai para lá enquanto o decodificador se prepara.
        let indice = novo / PEDACO;
        if !st.blocos.contains_key(&indice) && st.tamanho.is_none_or(|t| novo < t) {
            st.querem.insert(self.id, (indice, self.pressa));
            cv.notify_all();
        }
        Ok(novo)
    }
}

impl symphonia::core::io::MediaSource for LeitorHttp {
    fn is_seekable(&self) -> bool {
        self.tamanho().is_some()
    }

    fn byte_len(&self) -> Option<u64> {
        self.tamanho()
    }
}

impl Drop for LeitorHttp {
    fn drop(&mut self) {
        let mut st = travar(&self.comp.0);
        st.querem.remove(&self.id);
        st.lidos.remove(&self.id);
        st.leitores = st.leitores.saturating_sub(1);
        if st.leitores == 0 {
            // Ninguém mais lê: a thread para, e os pedaços ficam guardados um tempo.
            st.geracao += 1;
            st.baixando = false;
            st.largado_em = Some(Instant::now());
        }
        self.comp.1.notify_all();
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
pub(crate) mod testes {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// Um servidor HTTP mínimo, numa thread, que serve `dados` em `/musica` (com faixas, se `faixas`) e 404 no
    /// resto. Devolve o endereço base.
    pub(crate) fn servidor(dados: Vec<u8>, faixas: bool) -> String {
        servidor_contando(dados, faixas, false).0
    }

    /// Como [`servidor`], e conta quantos pedidos chegaram a `/musica`. `lento`: manda 16 KB a cada 5 ms.
    pub(crate) fn servidor_contando(
        dados: Vec<u8>,
        faixas: bool,
        lento: bool,
    ) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        let ouvinte = TcpListener::bind("127.0.0.1:0").expect("porta");
        let base = format!("http://{}", ouvinte.local_addr().expect("endereço"));
        let dados = Arc::new(dados);
        let pedidos = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let contador = pedidos.clone();
        std::thread::spawn(move || {
            for conexao in ouvinte.incoming().flatten() {
                let dados = dados.clone();
                let contador = contador.clone();
                std::thread::spawn(move || {
                    let mut leitor = BufReader::new(conexao.try_clone().expect("clone"));
                    let mut primeira = String::new();
                    if leitor.read_line(&mut primeira).is_err() {
                        return;
                    }
                    let mut de = 0u64;
                    loop {
                        let mut linha = String::new();
                        if leitor.read_line(&mut linha).unwrap_or(0) == 0 || linha.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = linha.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            de = v.trim().trim_end_matches('-').parse().unwrap_or(0);
                        }
                    }
                    let mut conexao = conexao;
                    if !primeira.contains("/musica") {
                        let _ = conexao.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                        return;
                    }
                    contador.fetch_add(1, Ordering::SeqCst);
                    let total = dados.len() as u64;
                    let de = if faixas { de.min(total) } else { 0 };
                    let cabeca = if faixas {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {de}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            total.saturating_sub(1),
                            total - de
                        )
                    } else {
                        format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n")
                    };
                    let _ = conexao.write_all(cabeca.as_bytes());
                    if lento {
                        for pedaco in dados[de as usize..].chunks(16 * 1024) {
                            if conexao.write_all(pedaco).is_err() {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(5));
                        }
                    } else {
                        let _ = conexao.write_all(&dados[de as usize..]);
                    }
                });
            }
        });
        (base, pedidos)
    }

    fn dados(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 31 % 251) as u8).collect()
    }

    #[test]
    fn le_tudo_e_pula_para_qualquer_ponto() {
        for faixas in [true, false] {
            let original = dados(300_001);
            let base = servidor(original.clone(), faixas);
            let mut l = LeitorHttp::abrir(&Endereco::novo(format!("{base}/musica"))).expect("abre");
            assert_eq!(l.tamanho(), Some(300_001), "faixas={faixas}");
            // Pula para perto do fim (o download ainda não chegou lá) e lê.
            l.seek(SeekFrom::Start(280_000)).expect("pula");
            let mut fim = Vec::new();
            l.read_to_end(&mut fim).expect("fim");
            assert_eq!(fim, original[280_000..], "faixas={faixas}");
            // Volta ao começo e lê tudo.
            l.seek(SeekFrom::Start(0)).expect("volta");
            let mut tudo = Vec::new();
            l.read_to_end(&mut tudo).expect("tudo");
            assert_eq!(tudo.len(), original.len());
            assert!(tudo == original, "faixas={faixas}: o conteúdo bate");
            assert_eq!(l.seek(SeekFrom::End(-1)).expect("do fim"), 300_000);
            let mut um = [0u8; 4];
            assert_eq!(l.read(&mut um).expect("último"), 1);
            assert_eq!(um[0], original[300_000]);
            assert!(l.seek(SeekFrom::Current(-400_000)).is_err(), "antes do começo");
        }
    }

    #[test]
    fn tocador_e_pre_analise_baixam_a_faixa_uma_vez() {
        let original = dados(700_001);
        let (base, pedidos) = servidor_contando(original.clone(), true, false);
        let e = Endereco::novo(format!("{base}/musica"));
        let mut tocador = LeitorHttp::abrir(&e).expect("abre");
        let mut analise = LeitorHttp::abrir_sem_pressa(&e).expect("abre de novo");
        let outro = std::thread::spawn(move || {
            let mut v = Vec::new();
            analise.read_to_end(&mut v).expect("lê");
            v
        });
        let mut v = Vec::new();
        tocador.read_to_end(&mut v).expect("lê");
        assert!(v == original && outro.join().expect("thread") == original, "os dois leem tudo certo");
        assert_eq!(pedidos.load(Ordering::SeqCst), 1, "um download só");
        // Largada, a faixa fica guardada: abrir de novo não pede nada ao servidor.
        drop(tocador);
        let mut de_novo = LeitorHttp::abrir(&e).expect("abre do guardado");
        de_novo.seek(SeekFrom::Start(500_000)).expect("pula");
        let mut fim = Vec::new();
        de_novo.read_to_end(&mut fim).expect("lê");
        assert!(fim == original[500_000..]);
        assert_eq!(pedidos.load(Ordering::SeqCst), 1, "veio da memória");
    }

    #[test]
    fn largada_pela_metade_retoma_do_que_falta() {
        let original = dados(2_000_001);
        let (base, pedidos) = servidor_contando(original.clone(), true, true);
        let e = Endereco::novo(format!("{base}/musica"));
        {
            let mut l = LeitorHttp::abrir(&e).expect("abre");
            let mut um = vec![0u8; 100];
            l.read_exact(&mut um).expect("lê o começo");
        }
        let mut l = LeitorHttp::abrir(&e).expect("abre de novo");
        let mut v = Vec::new();
        l.read_to_end(&mut v).expect("lê");
        assert!(v == original, "o conteúdo bate");
        // O servidor lento ainda estava mandando quando o primeiro saiu: o segundo retoma com um pedido novo.
        assert_eq!(pedidos.load(Ordering::SeqCst), 2, "retoma uma vez");
    }

    #[test]
    fn partes_viram_um_arquivo_so() {
        let pedacos = [dados(150_001), dados(70_000), dados(200_123)];
        let partes: Vec<(String, u64)> =
            pedacos.iter().map(|p| (format!("{}/musica", servidor(p.clone(), true)), p.len() as u64)).collect();
        let original: Vec<u8> = pedacos.concat();
        let mut e = Endereco::novo("hls://teste/partes");
        e.partes = partes;
        let mut l = LeitorHttp::abrir(&e).expect("abre");
        assert_eq!(l.tamanho(), Some(original.len() as u64));
        // Pula para o meio da segunda parte e lê até o fim (atravessa a terceira).
        l.seek(SeekFrom::Start(180_000)).expect("pula");
        let mut fim = Vec::new();
        l.read_to_end(&mut fim).expect("fim");
        assert!(fim == original[180_000..], "do meio da segunda até o fim");
        l.seek(SeekFrom::Start(0)).expect("volta");
        let mut tudo = Vec::new();
        l.read_to_end(&mut tudo).expect("tudo");
        assert!(tudo == original, "as partes juntas");
        assert_eq!(parte_de(&e.partes, 0), (0, 0));
        assert_eq!(parte_de(&e.partes, 150_001), (1, 0));
        assert_eq!(parte_de(&e.partes, 150_002), (1, 1));
        assert_eq!(parte_de(&e.partes, 10_000_000), (2, 200_123), "passado o fim");
    }

    #[test]
    fn ao_vivo_segue_depois_da_conexao_fechar_e_solta_o_passado() {
        // Cada conexão manda 300 KB e fecha: a rádio continua, e a memória fica limitada.
        let mut e = Endereco::novo(format!("{}/musica", servidor(dados(300_000), false)));
        e.ao_vivo = true;
        let mut l = LeitorHttp::abrir(&e).expect("abre");
        assert_eq!(l.tamanho(), None, "ao vivo não tem tamanho");
        let mut buf = vec![0u8; 32 * 1024];
        let mut lidos = 0usize;
        let mut maximo_na_memoria = 0usize;
        while lidos < 3_000_000 {
            let n = l.read(&mut buf).expect("lê sem acabar");
            assert!(n > 0, "a transmissão não acaba");
            lidos += n;
            maximo_na_memoria = maximo_na_memoria.max(travar(&l.comp.0).blocos.len());
        }
        assert!(maximo_na_memoria <= GUARDA_AO_VIVO as usize + 4, "{maximo_na_memoria} pedaços na memória");
        drop(l);
        // Largada, a rádio não fica guardada: reabrir começa uma transmissão nova (do pedaço 0).
        let l = LeitorHttp::abrir(&e).expect("reabre");
        assert_eq!(l.pos, 0);
    }

    #[test]
    fn quem_toca_vem_primeiro() {
        let blocos: HashMap<u64, Vec<u8>> = [(3, vec![0])].into_iter().collect();
        let querem: HashMap<u64, (u64, bool)> = [(1, (5, false)), (2, (40, true))].into_iter().collect();
        assert_eq!(escolher_quero(&querem, &blocos), Some(40), "o tocador, mesmo mais longe");
        let querem: HashMap<u64, (u64, bool)> =
            [(1, (9, false)), (2, (5, false)), (3, (3, true))].into_iter().collect();
        assert_eq!(escolher_quero(&querem, &blocos), Some(5), "o pedaço 3 já chegou; entre iguais, o mais perto");
        assert_eq!(escolher_quero(&HashMap::new(), &blocos), None);
    }

    #[test]
    fn guarda_poucas_faixas_largadas() {
        let mut reg = Registro::new();
        let agora = Instant::now();
        for i in 0..5u64 {
            let estado = Estado { largado_em: Some(agora - Duration::from_secs(i)), ..Default::default() };
            reg.insert((format!("faixa{i}"), Vec::new()), Arc::new((Mutex::new(estado), Condvar::new())));
        }
        let aberta = Estado { leitores: 1, ..Default::default() };
        reg.insert(("aberta".into(), Vec::new()), Arc::new((Mutex::new(aberta), Condvar::new())));
        limpar(&mut reg, agora);
        let mut ficaram: Vec<String> = reg.keys().map(|k| k.0.clone()).collect();
        ficaram.sort();
        assert_eq!(ficaram, ["aberta", "faixa0", "faixa1", "faixa2"], "as 3 largadas há menos tempo e a aberta");
        limpar(&mut reg, agora + GUARDA);
        assert_eq!(reg.len(), 1, "passado o tempo, só a aberta");
    }

    #[test]
    fn endereco_que_nao_existe_da_erro() {
        let base = servidor(dados(10), true);
        let erro = LeitorHttp::abrir(&Endereco::novo(format!("{base}/outra"))).err().expect("404");
        assert!(erro.to_string().contains("404"), "{erro}");
        assert!(LeitorHttp::abrir(&Endereco::novo("http://127.0.0.1:9/nada")).is_err(), "ninguém escutando");
    }

    /// Um WAV de `segundos` com um tom, 16 bits, mono, na taxa `taxa`.
    fn wav(taxa: u32, segundos: f32) -> Vec<u8> {
        let n = (taxa as f32 * segundos) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + n * 2).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&taxa.to_le_bytes());
        v.extend_from_slice(&(taxa * 2).to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let x = (i as f32 * 440.0 * std::f32::consts::TAU / taxa as f32).sin() * 12_000.0;
            v.extend_from_slice(&(x as i16).to_le_bytes());
        }
        v
    }

    #[test]
    fn toca_um_wav_pela_rede() {
        let base = servidor(wav(8000, 3.0), true);
        let mut e = Endereco::novo(format!("{base}/musica"));
        e.cabecalhos = vec![("User-Agent".into(), "teste".into())];
        let mut fonte = crate::fonte::Fonte::abrir_endereco(&e, 8000).expect("abre e reconhece o WAV");
        assert!((fonte.duracao_s() - 3.0).abs() < 0.01, "{}", fonte.duracao_s());
        // Pula para a metade e lê até o fim: sobra metade do som.
        let onde = fonte.ir(1.5);
        assert!((onde - 1.5).abs() < 0.1, "{onde}");
        let mut som = Vec::new();
        while fonte.proximo(&mut som) {}
        let quadros = som.len() / 2;
        assert!((11_000..=13_000).contains(&quadros), "{quadros} quadros depois de 1,5 s");
        assert!(som.iter().any(|v| v.abs() > 0.2), "tem som de verdade");
        let origem = crate::Origem::Endereco(Endereco::novo(format!("{base}/musica?token=segredo")));
        assert!(!origem.to_string().contains("segredo"), "o registro não leva a chave");
        assert!(crate::fonte::Fonte::abrir_origem(&origem, 8000).is_ok());
    }

    #[test]
    fn extensao_e_registro() {
        let mut e = Endereco::novo("https://x.com/a/faixa.MP3?sig=segredo&k=1");
        assert_eq!(e.extensao().as_deref(), Some("mp3"));
        assert_eq!(e.para_registro(), "https://x.com/a/faixa.MP3");
        e.formato = Some(".m4a".into());
        assert_eq!(e.extensao().as_deref(), Some("m4a"));
        assert_eq!(Endereco::novo("https://x.com/videoplayback?id=1").extensao(), None);
        assert_eq!(Endereco::novo("https://x.com/").extensao(), None);
    }
}
