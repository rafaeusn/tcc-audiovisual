//! O reconhecimento pelo som no Player (fase 2, parte 3): uma thread pergunta ao Shazam (`reconhecer`) e a tela só lê
//! o resultado. Também decide quando reconhecer sozinho: com um app que não diz o que toca, de tempos em tempos, e mais
//! devagar quando o Shazam não acha ou pede um tempo.

use reconhecer::{Falha, Reconhecida};
use sessao::Capa;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Depois de achar, reconhece de novo (sozinho) só depois disso: a música pode ter mudado (um set de DJ).
const DEPOIS_DE_ACHAR: Duration = Duration::from_secs(60);
/// O Shazam não achou: tenta de novo mais cedo, em outro trecho.
const DEPOIS_DE_NAO_ACHAR: Duration = Duration::from_secs(30);
/// O Shazam pediu um tempo (muitos pedidos).
const DEPOIS_DO_LIMITE: Duration = Duration::from_secs(300);
/// A música reconhecida vale enquanto o som segue; silêncio por tanto tempo, ela sai.
pub const SILENCIO_ESQUECE: Duration = Duration::from_secs(15);

/// O que aconteceu com um pedido (`por_toque`: a pessoa pediu, e quer saber o resultado).
#[derive(Debug, PartialEq)]
pub enum Evento {
    Achou { titulo: String, artista: String, por_toque: bool },
    NaoAchou { por_toque: bool },
    Falhou { motivo: String, por_toque: bool },
}

struct Pedido {
    geracao: u64,
    som: Vec<f32>,
    fim_do_trecho: Instant,
    por_toque: bool,
}

struct Resposta {
    geracao: u64,
    fim_do_trecho: Instant,
    por_toque: bool,
    resultado: Result<Option<Reconhecida>, Falha>,
    /// A capa da reconhecida, já baixada e decodificada (na thread do reconhecimento, nunca na da tela).
    capa: Option<Arc<Capa>>,
}

/// Baixa e decodifica a capa que o Shazam mandou (até 8 MB; a que não chega ou não decodifica fica de fora).
fn baixar_capa(endereco: &str) -> Option<Arc<Capa>> {
    match tocador::rede::baixar_pequeno(endereco, 8 * 1024 * 1024) {
        Ok(bytes) => Capa::decodificar(&bytes).map(Arc::new),
        Err(e) => {
            log::debug!("capa da reconhecida não baixada: {e}");
            None
        }
    }
}

pub struct Reconhecedor {
    pedidos: Option<Sender<Pedido>>,
    respostas: Receiver<Resposta>,
    geracao: u64,
    reconhecendo: bool,
    /// A última música reconhecida e o instante em que o trecho dela terminou.
    reconhecida: Option<(Reconhecida, Instant)>,
    capa: Option<Arc<Capa>>,
    /// Quando pode reconhecer sozinho de novo.
    proximo: Option<Instant>,
}

impl Reconhecedor {
    pub fn iniciar() -> Self {
        let (envio, fila) = channel::<Pedido>();
        let (resposta, respostas) = channel();
        let criada = std::thread::Builder::new().name("reconhecer".into()).spawn(move || {
            while let Ok(p) = fila.recv() {
                let resultado = reconhecer::reconhecer(&p.som);
                let capa = match &resultado {
                    Ok(Some(m)) => m.capa.as_deref().and_then(baixar_capa),
                    _ => None,
                };
                let r = Resposta {
                    geracao: p.geracao,
                    fim_do_trecho: p.fim_do_trecho,
                    por_toque: p.por_toque,
                    resultado,
                    capa,
                };
                if resposta.send(r).is_err() {
                    break;
                }
            }
        });
        let pedidos = match criada {
            Ok(_) => Some(envio),
            Err(e) => {
                log::warn!("reconhecimento desligado: {e}");
                None
            }
        };
        Self { pedidos, respostas, geracao: 0, reconhecendo: false, reconhecida: None, capa: None, proximo: None }
    }

    pub fn reconhecendo(&self) -> bool {
        self.reconhecendo
    }

    /// Pede o reconhecimento de 12 s de som a 16 kHz (que acabaram em `fim_do_trecho`). Falso se já há um a caminho.
    pub fn pedir(&mut self, som: Vec<f32>, fim_do_trecho: Instant, por_toque: bool) -> bool {
        if self.reconhecendo {
            return false;
        }
        let pedido = Pedido { geracao: self.geracao, som, fim_do_trecho, por_toque };
        self.reconhecendo = self.pedidos.as_ref().is_some_and(|p| p.send(pedido).is_ok());
        self.reconhecendo
    }

    /// Recolhe a resposta que chegou (uma por quadro basta).
    pub fn quadro(&mut self, agora: Instant) -> Option<Evento> {
        let r = self.respostas.try_recv().ok()?;
        if r.geracao != self.geracao {
            return None;
        }
        self.reconhecendo = false;
        let por_toque = r.por_toque;
        Some(match r.resultado {
            Ok(Some(m)) => {
                log::info!(
                    "reconhecida: {} — {} (ISRC {:?}, trecho em {:?} s, capa {})",
                    m.titulo,
                    m.artista,
                    m.isrc,
                    m.inicio_s,
                    r.capa.as_ref().map_or_else(|| "não veio".to_string(), |c| format!("{}x{}", c.largura, c.altura))
                );
                self.proximo = Some(agora + DEPOIS_DE_ACHAR);
                let evento = Evento::Achou { titulo: m.titulo.clone(), artista: m.artista.clone(), por_toque };
                self.reconhecida = Some((m, r.fim_do_trecho));
                self.capa = r.capa;
                evento
            }
            Ok(None) => {
                log::info!("o Shazam não reconheceu o trecho");
                self.proximo = Some(agora + DEPOIS_DE_NAO_ACHAR);
                self.reconhecida = None;
                self.capa = None;
                Evento::NaoAchou { por_toque }
            }
            Err(f) => {
                log::warn!("reconhecimento falhou: {f}");
                self.proximo = Some(agora + if f == Falha::Limite { DEPOIS_DO_LIMITE } else { DEPOIS_DE_ACHAR });
                Evento::Falhou { motivo: f.to_string(), por_toque }
            }
        })
    }

    /// Já pode reconhecer sozinho.
    pub fn hora_do_automatico(&self, agora: Instant) -> bool {
        !self.reconhecendo && self.proximo.is_none_or(|p| agora >= p)
    }

    /// A música reconhecida e o instante em que o trecho dela terminou.
    pub fn reconhecida(&self) -> Option<(&Reconhecida, Instant)> {
        self.reconhecida.as_ref().map(|(r, fim)| (r, *fim))
    }

    /// A capa da música reconhecida, quando o Shazam mandou uma e ela chegou.
    pub fn capa(&self) -> Option<Arc<Capa>> {
        self.capa.clone()
    }

    /// O som parou (ou o app passou a dizer o que toca): a reconhecida sai, e o que estava a caminho não vale.
    pub fn esquecer(&mut self) {
        self.capa = None;
        if self.reconhecida.take().is_some() || self.reconhecendo {
            self.geracao += 1;
            self.reconhecendo = false;
            self.proximo = None;
        }
    }
}

/// Onde a música reconhecida está agora: o começo do trecho, mais o trecho, mais o tempo desde que ele acabou.
pub fn posicao_agora(r: &Reconhecida, fim_do_trecho: Instant, agora: Instant) -> Option<f64> {
    let inicio = r.inicio_s?;
    Some(inicio + reconhecer::SEGUNDOS as f64 + agora.saturating_duration_since(fim_do_trecho).as_secs_f64())
}

/// A música reconhecida como o "tocando agora" de um app (para a tela e para o modo preciso).
pub fn faixa_reconhecida(r: &Reconhecida) -> sessao::Faixa {
    sessao::Faixa {
        titulo: r.titulo.clone(),
        artista: r.artista.clone(),
        album: r.album.clone().unwrap_or_default(),
        app: "Reconhecida pelo som".into(),
    }
}

/// A música que o app diz é a que o Shazam reconheceu (para levar o ISRC dela ao Match).
pub fn e_a_mesma(f: &sessao::Faixa, r: &Reconhecida) -> bool {
    use provedores::casador::{limpar_titulo, parecido};
    parecido(&limpar_titulo(&f.titulo), &limpar_titulo(&r.titulo)) >= 0.8
}

#[cfg(test)]
mod testes {
    use super::*;

    fn musica(titulo: &str, inicio: Option<f64>) -> Reconhecida {
        Reconhecida { titulo: titulo.into(), artista: "The Weeknd".into(), inicio_s: inicio, ..Default::default() }
    }

    #[test]
    fn a_posicao_anda_desde_o_fim_do_trecho() {
        let fim = Instant::now();
        let p = posicao_agora(&musica("Blinding Lights", Some(41.3)), fim, fim + Duration::from_secs(5));
        assert!(p.is_some_and(|p| (p - (41.3 + 12.0 + 5.0)).abs() < 1e-6), "{p:?}");
        assert_eq!(posicao_agora(&musica("x", None), fim, fim), None);
    }

    #[test]
    fn reconhece_a_mesma_musica_do_app_pelo_titulo() {
        let f = |t: &str| sessao::Faixa { titulo: t.into(), ..Default::default() };
        let r = musica("Blinding Lights", None);
        assert!(e_a_mesma(&f("Blinding Lights (Official Video)"), &r));
        assert!(!e_a_mesma(&f("Save Your Tears"), &r));
        let como_faixa = faixa_reconhecida(&Reconhecida { album: Some("After Hours".into()), ..r });
        assert_eq!((como_faixa.titulo.as_str(), como_faixa.album.as_str()), ("Blinding Lights", "After Hours"));
    }

    #[test]
    fn sem_pedido_nao_ha_evento_e_o_automatico_ja_pode() {
        let mut r = Reconhecedor::iniciar();
        let agora = Instant::now();
        assert!(r.hora_do_automatico(agora));
        assert_eq!(r.quadro(agora), None);
        assert!(r.reconhecida().is_none());
        // Silêncio: a thread responde "não achou" sem perguntar ao Shazam.
        assert!(r.pedir(vec![0.0; reconhecer::TAXA as usize * reconhecer::SEGUNDOS], agora, true));
        assert!(!r.pedir(Vec::new(), agora, true), "um de cada vez");
        let mut evento = None;
        for _ in 0..200 {
            evento = r.quadro(agora);
            if evento.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(evento, Some(Evento::NaoAchou { por_toque: true }));
        assert!(!r.hora_do_automatico(agora), "espera antes de tentar de novo");
        assert!(r.hora_do_automatico(agora + DEPOIS_DE_NAO_ACHAR));
    }
}
