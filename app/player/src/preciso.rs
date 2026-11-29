//! O modo preciso (fase 2, parte 1): a música de outro app conduzida pela pré-análise, alinhada ao som ao vivo.
//!
//! A música que o "tocando agora" do Windows diz vira uma faixa de serviço "escuta" ([`musica_de_fora`]); o `Local` a
//! casa num provedor com áudio e a pré-analisa. Aqui fica o relógio da música: o alinhamento ([`preanalise::alinhar`]) roda
//! numa thread própria a cada [`REALINHAR`], e logo quando a posição do app pula. Sem um alinhamento confiável há
//! [`SEM_CONFIANCA`], o visual volta ao ao vivo.

use biblioteca::{Musica, Remota};
use preanalise::Analise;
use preanalise::alinhar::{Alinhamento, Referencia};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// O serviço de mentira das faixas de fora: nenhum provedor se chama assim, então o Match acha a gravação.
pub const SERVICO: &str = "escuta";
/// Alinhado, confere de novo de tanto em tanto.
const REALINHAR: Duration = Duration::from_secs(10);
/// Ainda sem alinhar (ou depois de perder): tenta de novo mais cedo.
const TENTAR_DE_NOVO: Duration = Duration::from_secs(2);
/// Tocando sem nenhum alinhamento confiável por tanto tempo, o relógio não vale mais.
const SEM_CONFIANCA: Duration = Duration::from_secs(30);
/// A posição do app longe do relógio mais que isso: a pessoa pulou.
const PULO_S: f64 = 2.0;
/// A busca do realinhamento, em volta do relógio.
const BUSCA_PERTO_S: f64 = 3.0;
/// A busca da primeira vez, em volta do que o app diz (o clipe pode ter outra introdução).
const BUSCA_LARGA_S: f64 = 20.0;

/// Um realinhamento perto assim do relógio só confirma o relógio.
const CONFIRMA_S: f64 = 0.12;

/// Se um alinhamento vale. Sem relógio, só um ponto único (num trecho que se repete, qualquer repetição casaria igual);
/// com relógio, o que cai perto dele confirma, e um ponto longe só vale se for único.
fn aceitar(a: &Alinhamento, relogio: Option<f64>) -> bool {
    match relogio {
        Some(t) if (t - a.instante_s).abs() <= CONFIRMA_S => a.confiavel(),
        _ => a.unico(),
    }
}

/// A música de outro app como faixa de serviço "escuta". `None` se não há o que procurar (sem título).
pub fn musica_de_fora(f: &sessao::Faixa, duracao_s: f64) -> Option<Musica> {
    let titulo = f.titulo.trim();
    if titulo.is_empty() {
        return None;
    }
    let id = format!("{:016x}", codigo(&format!("{}\u{1f}{}", titulo.to_lowercase(), f.artista.trim().to_lowercase())));
    Some(Musica {
        caminho: PathBuf::from(format!("{SERVICO}:{id}")),
        titulo: titulo.to_string(),
        artista: f.artista.trim().to_string(),
        album: f.album.trim().to_string(),
        duracao_s: if duracao_s.is_finite() && duracao_s > 1.0 { duracao_s } else { 0.0 },
        remota: Some(Remota { servico: SERVICO.into(), id, fonte: f.app.clone(), ..Default::default() }),
        ..Default::default()
    })
}

/// As palavras para procurar a música de fora no acervo: as duas mais longas do título limpo (o acervo exige todas as
/// palavras, e o título do app traz às vezes um "- Hardstyle" ou "(feat. X)" que a etiqueta não tem).
pub fn palavras_de_busca(titulo: &str) -> String {
    let limpo = provedores::casador::limpar_titulo(titulo);
    let mut palavras: Vec<&str> = limpo.split_whitespace().filter(|p| p.chars().count() >= 3).collect();
    if palavras.is_empty() {
        return limpo;
    }
    palavras.sort_by_key(|p| std::cmp::Reverse(p.chars().count()));
    palavras.truncate(2);
    palavras.join(" ")
}

/// A música do computador que é a mesma da de fora, entre os `candidatos` (o casador decide: título, artista e
/// duração, com o desconto de outra versão).
pub fn par_no_computador<'a>(de_fora: &Musica, candidatos: &'a [Musica]) -> Option<&'a Musica> {
    let faixa = |m: &Musica| provedores::Faixa {
        servico: SERVICO.into(),
        id: m.caminho.to_string_lossy().into_owned(),
        titulo: m.titulo.clone(),
        artistas: if m.artista.is_empty() { Vec::new() } else { vec![m.artista.clone()] },
        duracao_s: Some(m.duracao_s).filter(|d| *d > 0.0),
        ..Default::default()
    };
    let locais: Vec<&Musica> = candidatos.iter().filter(|m| !m.e_remota()).collect();
    let faixas: Vec<provedores::Faixa> = locais.iter().map(|m| faixa(m)).collect();
    provedores::casador::melhor_par(&faixa(de_fora), &faixas).map(|(i, _)| locais[i])
}

/// FNV-1a de 64 bits: a chave da faixa não muda entre aberturas (o par fica guardado por ela).
fn codigo(texto: &str) -> u64 {
    texto.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// O instante da música, andando sozinho enquanto toca.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Relogio {
    musica_s: f64,
    em: Instant,
    tocando: bool,
}

impl Relogio {
    fn agora(&self, agora: Instant) -> f64 {
        let extra = if self.tocando { agora.saturating_duration_since(self.em).as_secs_f64() } else { 0.0 };
        self.musica_s + extra
    }

    fn tocar(&mut self, tocando: bool, agora: Instant) {
        if tocando != self.tocando {
            self.musica_s = self.agora(agora);
            self.em = agora;
            self.tocando = tocando;
        }
    }
}

struct Pedido {
    geracao: u64,
    referencia: Arc<Referencia>,
    /// Segundos em relação a `instante` (a amostra mais nova), e o valor.
    vivo: Vec<(f64, [f32; 2])>,
    instante: Instant,
    centro_s: f64,
    busca_s: f64,
}

struct Resposta {
    geracao: u64,
    instante: Instant,
    alinhamento: Option<Alinhamento>,
}

/// O que o modo preciso olha a cada quadro.
pub struct Entrada<'a> {
    pub agora: Instant,
    /// O app de fora está tocando.
    pub tocando: bool,
    /// A posição que o app diz agora (`None`: ele não informa).
    pub posicao_s: Option<f64>,
    pub analise: Option<&'a Arc<Analise>>,
}

pub struct Preciso {
    /// A faixa de agora (a chave dela) e a análise de que a curva saiu.
    faixa: Option<PathBuf>,
    referencia: Option<(usize, Arc<Referencia>)>,
    relogio: Option<Relogio>,
    /// O relógio menos a posição do app, no último alinhamento (a gravação achada pode ter outra introdução).
    desvio_do_app: Option<f64>,
    ultimo_bom: Option<Instant>,
    /// Quando pedir o próximo alinhamento (`None`: já).
    proximo: Option<Instant>,
    geracao: u64,
    esperando: bool,
    pedidos: Option<Sender<Pedido>>,
    respostas: Receiver<Resposta>,
}

impl Default for Preciso {
    fn default() -> Self {
        Self::iniciar()
    }
}

impl Preciso {
    pub fn iniciar() -> Self {
        let (envio, fila) = channel::<Pedido>();
        let (resposta, respostas) = channel();
        let criada = std::thread::Builder::new().name("alinhar".into()).spawn(move || {
            while let Ok(p) = fila.recv() {
                let alinhamento = preanalise::alinhar::alinhar(&p.referencia, &p.vivo, p.centro_s, p.busca_s);
                if resposta.send(Resposta { geracao: p.geracao, instante: p.instante, alinhamento }).is_err() {
                    break;
                }
            }
        });
        let pedidos = match criada {
            Ok(_) => Some(envio),
            Err(e) => {
                log::warn!("modo preciso desligado: {e}");
                None
            }
        };
        Self {
            faixa: None,
            referencia: None,
            relogio: None,
            desvio_do_app: None,
            ultimo_bom: None,
            proximo: None,
            geracao: 0,
            esperando: false,
            pedidos,
            respostas,
        }
    }

    /// Outra faixa (ou nenhuma): esquece o relógio e o que estava a caminho.
    pub fn trocar_faixa(&mut self, faixa: Option<PathBuf>) {
        if self.faixa != faixa {
            self.faixa = faixa;
            self.esquecer();
            self.referencia = None;
        }
    }

    fn esquecer(&mut self) {
        self.relogio = None;
        self.desvio_do_app = None;
        self.ultimo_bom = None;
        self.geracao += 1;
        self.esperando = false;
        self.proximo = None;
    }

    /// Está alinhado (o visual pode ser conduzido pela análise).
    pub fn alinhado(&self) -> bool {
        self.relogio.is_some()
    }

    /// O instante da música agora, se está alinhado.
    pub fn instante(&self, agora: Instant) -> Option<f64> {
        self.relogio.map(|r| r.agora(agora))
    }

    /// Um quadro: recolhe os alinhamentos prontos, segue a pausa, percebe o pulo e pede o próximo alinhamento.
    /// `fluxo` é chamado só quando um alinhamento vai ser pedido.
    pub fn passo(&mut self, e: &Entrada, fluxo: impl FnOnce() -> Vec<(Instant, [f32; 2])>) {
        while let Ok(r) = self.respostas.try_recv() {
            if r.geracao != self.geracao {
                continue;
            }
            self.esperando = false;
            self.receber(r, e);
        }
        let Some(analise) = e.analise else {
            self.referencia = None;
            return;
        };
        let chave = Arc::as_ptr(analise) as usize;
        if self.referencia.as_ref().is_none_or(|(c, _)| *c != chave) {
            self.esquecer();
            self.referencia = Some((chave, Arc::new(Referencia::dos_ataques(&analise.ataques, analise.duracao_s))));
        }
        if let Some(r) = self.relogio.as_mut() {
            r.tocar(e.tocando, e.agora);
        }
        // A pessoa pulou (no app): o relógio não vale; realinha já, em volta do lugar novo.
        if let (Some(r), Some(p), Some(desvio)) = (self.relogio, e.posicao_s, self.desvio_do_app)
            && (r.agora(e.agora) - (p + desvio)).abs() > PULO_S
        {
            log::info!("modo preciso: a posição do app pulou; realinhando");
            self.esquecer();
            self.desvio_do_app = Some(desvio);
        }
        if e.tocando
            && self.relogio.is_some()
            && self.ultimo_bom.is_some_and(|b| e.agora.saturating_duration_since(b) > SEM_CONFIANCA)
        {
            log::info!("modo preciso: sem alinhamento confiável há {SEM_CONFIANCA:?}; de volta ao ao vivo");
            self.relogio = None;
        }
        if !e.tocando || self.esperando || self.proximo.is_some_and(|p| e.agora < p) {
            return;
        }
        let Some((_, referencia)) = &self.referencia else { return };
        let duracao = analise.duracao_s;
        let (centro, busca) = match (self.relogio, e.posicao_s) {
            (Some(r), _) => (r.agora(e.agora), BUSCA_PERTO_S),
            (None, Some(p)) => (p + self.desvio_do_app.unwrap_or(0.0), BUSCA_LARGA_S),
            // O app não diz a posição: procura na música inteira.
            (None, None) => (duracao / 2.0, duracao / 2.0 + 1.0),
        };
        let amostras = fluxo();
        let Some(&(instante, _)) = amostras.last() else { return };
        let vivo = amostras.iter().map(|(t, v)| (-instante.saturating_duration_since(*t).as_secs_f64(), *v)).collect();
        let pedido = Pedido {
            geracao: self.geracao,
            referencia: referencia.clone(),
            vivo,
            instante,
            centro_s: centro - e.agora.saturating_duration_since(instante).as_secs_f64(),
            busca_s: busca,
        };
        if self.pedidos.as_ref().is_some_and(|p| p.send(pedido).is_ok()) {
            self.esperando = true;
        }
        self.proximo = Some(e.agora + if self.relogio.is_some() { REALINHAR } else { TENTAR_DE_NOVO });
    }

    fn receber(&mut self, r: Resposta, e: &Entrada) {
        let Some(a) = r.alinhamento else { return };
        // O relógio no instante do ao vivo que foi comparado.
        let esperado = self.relogio.map(|mut c| {
            c.tocar(true, r.instante);
            c.agora(r.instante)
        });
        if !aceitar(&a, esperado) {
            log::debug!(
                "modo preciso: não aceito ({:.2}, contraste {:.2}, único {:.2})",
                a.correlacao,
                a.contraste,
                a.unicidade
            );
            return;
        }
        if esperado.is_none_or(|t| (t - a.instante_s).abs() > CONFIRMA_S) {
            log::info!(
                "modo preciso: alinhado em {:.2} s (correlação {:.2}, contraste {:.2}, único {:.2})",
                a.instante_s,
                a.correlacao,
                a.contraste,
                a.unicidade
            );
        }
        let mut relogio = Relogio { musica_s: a.instante_s, em: r.instante, tocando: true };
        relogio.tocar(e.tocando, e.agora);
        self.desvio_do_app = e.posicao_s.map(|p| relogio.agora(e.agora) - p);
        self.relogio = Some(relogio);
        self.ultimo_bom = Some(e.agora);
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod testes {
    use super::*;

    fn faixa(titulo: &str, artista: &str) -> sessao::Faixa {
        sessao::Faixa { titulo: titulo.into(), artista: artista.into(), album: "Álbum".into(), app: "Spotify".into() }
    }

    #[test]
    fn a_faixa_de_fora_vira_faixa_de_servico_com_chave_estavel() {
        let m = musica_de_fora(&faixa(" Blinding Lights ", "The Weeknd"), 200.0).expect("tem título");
        let r = m.remota.as_ref().expect("é remota");
        assert_eq!(r.servico, SERVICO);
        assert_eq!(m.caminho, PathBuf::from(format!("{SERVICO}:{}", r.id)));
        assert_eq!((m.titulo.as_str(), m.duracao_s, r.fonte.as_str()), ("Blinding Lights", 200.0, "Spotify"));
        let de_novo = musica_de_fora(&faixa("blinding lights", "the weeknd"), 0.0).expect("tem título");
        assert_eq!(de_novo.caminho, m.caminho, "a mesma música, com outra caixa, é a mesma chave");
        assert_eq!(de_novo.duracao_s, 0.0);
        let outra = musica_de_fora(&faixa("Save Your Tears", "The Weeknd"), 200.0).expect("tem título");
        assert_ne!(outra.caminho, m.caminho);
        assert!(musica_de_fora(&faixa("  ", "Ninguém"), 10.0).is_none());
    }

    #[test]
    fn procura_pelas_palavras_mais_longas_do_titulo() {
        assert_eq!(palavras_de_busca("I'm so lucky! - Hardstyle"), "hardstyle lucky");
        assert_eq!(palavras_de_busca("Blinding Lights (Official Video)"), "blinding lights");
        assert_eq!(palavras_de_busca("Go"), "go");
    }

    #[test]
    fn acha_a_mesma_musica_no_computador_e_recusa_outra_versao() {
        let local = |titulo: &str, artista: &str, duracao: f64, caminho: &str| Musica {
            caminho: PathBuf::from(caminho),
            titulo: titulo.into(),
            artista: artista.into(),
            duracao_s: duracao,
            ..Default::default()
        };
        let de_fora = musica_de_fora(&faixa("Blinding Lights", "The Weeknd"), 200.0).expect("tem título");
        let candidatos = vec![
            local("Blinding Lights (Live)", "The Weeknd", 230.0, "C:/m/ao-vivo.mp3"),
            local("Blinding Lights", "The Weeknd", 201.0, "C:/m/certa.flac"),
            local("Blinding Lights", "Outro Artista", 200.0, "C:/m/cover.mp3"),
        ];
        let achada = par_no_computador(&de_fora, &candidatos).map(|m| m.caminho.clone());
        assert_eq!(achada, Some(PathBuf::from("C:/m/certa.flac")));
        let so_outras = &candidatos[..1];
        assert!(par_no_computador(&de_fora, so_outras).is_none(), "a versão ao vivo não é a mesma gravação");
        assert!(par_no_computador(&de_fora, &[]).is_none());
    }

    #[test]
    fn o_relogio_anda_so_tocando() {
        let t0 = Instant::now();
        let mut r = Relogio { musica_s: 10.0, em: t0, tocando: true };
        assert!((r.agora(t0 + Duration::from_secs(2)) - 12.0).abs() < 1e-9);
        r.tocar(false, t0 + Duration::from_secs(3));
        assert!((r.agora(t0 + Duration::from_secs(9)) - 13.0).abs() < 1e-9, "parado na pausa");
        r.tocar(true, t0 + Duration::from_secs(9));
        assert!((r.agora(t0 + Duration::from_secs(10)) - 14.0).abs() < 1e-9);
    }

    /// Uma análise de mentira, com ataques irregulares, e o ao vivo dela no instante `musica_s`.
    fn cenario(musica_s: f64, agora: Instant) -> (Arc<Analise>, Vec<(Instant, [f32; 2])>) {
        let mut ataques = Vec::new();
        let (mut t, mut x) = (0.3f64, 12345u64);
        while t < 200.0 {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let s = ((x >> 33) as f32) / (1u64 << 31) as f32;
            ataques.push(preanalise::Ataque { t, forca: 0.2 + 0.8 * s, grave: (s * 7.0).fract() });
            t += 0.15 + 0.45 * f64::from(s);
        }
        let analise = Arc::new(Analise { duracao_s: 200.0, ataques: ataques.clone(), ..Default::default() });
        let mut fluxo = Vec::new();
        for i in 0..700 {
            let atras = f64::from(700 - i) / 60.0;
            let m = musica_s - atras;
            let mut v = [0.05f32, 0.05];
            for a in &ataques {
                let p = a.forca * (-((m - a.t) / 0.02).powi(2) as f32).exp();
                v[0] = v[0].max(p * a.grave);
                v[1] = v[1].max(p * (1.0 - a.grave));
            }
            fluxo.push((agora - Duration::from_secs_f64(atras), v));
        }
        (analise, fluxo)
    }

    #[test]
    fn alinha_pela_posicao_do_app_e_conduz_pelo_relogio() {
        let agora = Instant::now();
        let (analise, fluxo) = cenario(80.0, agora);
        let mut p = Preciso::iniciar();
        p.trocar_faixa(Some(PathBuf::from("escuta:1")));
        // O app diz 78 s; a gravação achada está 2 s à frente (outra introdução).
        let e = Entrada { agora, tocando: true, posicao_s: Some(78.0), analise: Some(&analise) };
        p.passo(&e, || fluxo.clone());
        assert!(!p.alinhado(), "o alinhamento roda na outra thread");
        let fim = Instant::now() + Duration::from_secs(5);
        while !p.alinhado() && Instant::now() < fim {
            std::thread::sleep(Duration::from_millis(20));
            p.passo(&Entrada { agora, ..e }, Vec::new);
        }
        let t = p.instante(agora).expect("alinhado");
        assert!((t - 80.0).abs() < 0.05, "o relógio está em {t}");
        // O app pula 40 s: o relógio cai na hora e espera o realinhamento.
        let depois = agora + Duration::from_secs(1);
        p.passo(&Entrada { agora: depois, tocando: true, posicao_s: Some(119.0), analise: Some(&analise) }, Vec::new);
        assert!(!p.alinhado(), "a posição pulou");
        // Outra música: tudo de novo.
        p.trocar_faixa(Some(PathBuf::from("escuta:2")));
        assert!(p.instante(depois).is_none());
    }

    #[test]
    fn sem_relogio_so_aceita_ponto_unico_e_com_relogio_confirma_perto() {
        let a = |instante_s, unicidade| Alinhamento { instante_s, correlacao: 0.5, contraste: 0.5, unicidade };
        assert!(aceitar(&a(10.0, 0.2), None));
        assert!(!aceitar(&a(10.0, 0.01), None), "um trecho que se repete não basta para começar");
        assert!(aceitar(&a(10.05, 0.01), Some(10.0)), "perto do relógio, confirma mesmo ambíguo");
        assert!(!aceitar(&a(18.0, 0.01), Some(10.0)), "longe e ambíguo: fica o relógio");
        assert!(aceitar(&a(18.0, 0.2), Some(10.0)), "longe e único: o relógio estava errado");
        let fraco = Alinhamento { instante_s: 10.0, correlacao: 0.1, contraste: 0.05, unicidade: 0.5 };
        assert!(!aceitar(&fraco, Some(10.0)));
    }

    #[test]
    fn sem_analise_nao_alinha() {
        let mut p = Preciso::iniciar();
        let e = Entrada { agora: Instant::now(), tocando: true, posicao_s: Some(1.0), analise: None };
        p.passo(&e, || panic!("sem análise, o fluxo nem é lido"));
        assert!(!p.alinhado());
    }
}
