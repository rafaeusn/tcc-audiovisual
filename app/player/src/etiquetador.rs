//! Etiquetar as músicas do computador sem nome (fase 2, parte 4): uma de cada vez, com folga entre elas, o meio do
//! arquivo é reconhecido pelo som (o Shazam, pelo algoritmo do SongRec). O que ele disser fica no acervo (o arquivo da
//! pessoa não é reescrito) e a capa, na pasta de dados.

use biblioteca::Etiqueta;
use reconhecer::{Falha, ParaDezesseis, SEGUNDOS};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// A folga entre duas músicas (o Shazam não gosta de muitos pedidos seguidos).
const ENTRE: Duration = Duration::from_secs(20);
/// O Shazam pediu um tempo.
const DEPOIS_DO_LIMITE: Duration = Duration::from_secs(600);
/// Sem rede (ou outro erro): tenta a seguinte mais tarde.
const DEPOIS_DA_FALHA: Duration = Duration::from_secs(60);
const TAXA_DO_ARQUIVO: u32 = 48_000;

type Resposta = (PathBuf, Result<Option<Etiqueta>, Falha>);

pub struct Etiquetador {
    pedidos: Option<Sender<PathBuf>>,
    respostas: Receiver<Resposta>,
    ocupado: bool,
    proximo: Option<Instant>,
    /// Os que já foram mandados nesta abertura (até o acervo responder, eles continuam na lista).
    tentados: HashSet<PathBuf>,
    capas: Option<PathBuf>,
}

impl Etiquetador {
    /// `dados` é a pasta de dados (as capas reconhecidas ficam nela).
    pub fn iniciar(dados: Option<&Path>) -> Self {
        let capas = dados.map(|d| d.join("capas-reconhecidas"));
        let (envio, fila) = channel::<PathBuf>();
        let (resposta, respostas) = channel();
        let pasta = capas.clone();
        let criada = std::thread::Builder::new().name("etiquetar".into()).spawn(move || {
            while let Ok(arquivo) = fila.recv() {
                let r = etiquetar(&arquivo, pasta.as_deref());
                if resposta.send((arquivo, r)).is_err() {
                    break;
                }
            }
        });
        let pedidos = match criada {
            Ok(_) => Some(envio),
            Err(e) => {
                log::warn!("etiquetar desligado: {e}");
                None
            }
        };
        Self { pedidos, respostas, ocupado: false, proximo: None, tentados: HashSet::new(), capas }
    }

    /// Um quadro: recolhe o que chegou e, ligado e na hora, manda o próximo da lista. Devolve o que guardar no
    /// acervo (o arquivo e a etiqueta; `None` quando o Shazam não achou, para não tentar de novo).
    pub fn quadro(
        &mut self,
        ligado: bool,
        sem_etiqueta: &[PathBuf],
        agora: Instant,
    ) -> Option<(PathBuf, Option<Etiqueta>)> {
        let mut guardar = None;
        if let Ok((arquivo, r)) = self.respostas.try_recv() {
            self.ocupado = false;
            match r {
                Ok(e) => {
                    match &e {
                        Some(e) => log::info!("etiquetada: {} como {} — {}", arquivo.display(), e.titulo, e.artista),
                        None => log::info!("não reconhecida: {}", arquivo.display()),
                    }
                    self.proximo = Some(agora + ENTRE);
                    guardar = Some((arquivo, e));
                }
                Err(f) => {
                    log::warn!("etiquetar {} falhou: {f}", arquivo.display());
                    self.proximo = Some(agora + if f == Falha::Limite { DEPOIS_DO_LIMITE } else { DEPOIS_DA_FALHA });
                }
            }
        }
        if ligado
            && !self.ocupado
            && self.proximo.is_none_or(|p| agora >= p)
            && let Some(arquivo) = sem_etiqueta.iter().find(|a| !self.tentados.contains(*a))
            && self.pedidos.as_ref().is_some_and(|p| p.send(arquivo.clone()).is_ok())
        {
            self.tentados.insert(arquivo.clone());
            self.ocupado = true;
        }
        guardar
    }

    /// Onde fica a capa reconhecida de um arquivo (`None` sem pasta de dados).
    pub fn capa_de(&self, arquivo: &Path) -> Option<PathBuf> {
        self.capas.as_deref().map(|p| arquivo_da_capa(p, arquivo))
    }
}

/// O arquivo da capa reconhecida de uma música: um código do caminho dela, na pasta das capas.
pub fn arquivo_da_capa(pasta: &Path, arquivo: &Path) -> PathBuf {
    let codigo = arquivo
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    pasta.join(format!("{codigo:016x}.img"))
}

/// Os 12 s do meio do arquivo, mono a 16 kHz (o começo costuma ser silêncio ou introdução).
fn trecho_do_meio(arquivo: &Path) -> Option<Vec<f32>> {
    let mut fonte = tocador::fonte::Fonte::abrir(arquivo, TAXA_DO_ARQUIVO).ok()?;
    let duracao = fonte.duracao_s();
    if duracao > (SEGUNDOS * 2) as f64 {
        fonte.ir(duracao / 2.0 - SEGUNDOS as f64 / 2.0);
    }
    let querer = SEGUNDOS * TAXA_DO_ARQUIVO as usize;
    let (mut estereo, mut mono) = (Vec::new(), Vec::with_capacity(querer));
    while mono.len() < querer && fonte.proximo(&mut estereo) {
        mono.extend(estereo.as_chunks::<2>().0.iter().map(|q| (q[0] + q[1]) * 0.5));
        estereo.clear();
    }
    mono.truncate(querer);
    let mut dezesseis = Vec::with_capacity(querer / 3 + 1);
    ParaDezesseis::novo(TAXA_DO_ARQUIVO).empurrar(&mono, |v| dezesseis.push(v));
    Some(dezesseis)
}

/// Reconhece um arquivo e guarda a capa. Um arquivo que não abre conta como "não achou" (não adianta tentar de novo).
fn etiquetar(arquivo: &Path, capas: Option<&Path>) -> Result<Option<Etiqueta>, Falha> {
    let Some(trecho) = trecho_do_meio(arquivo) else { return Ok(None) };
    let Some(r) = reconhecer::reconhecer(&trecho)? else { return Ok(None) };
    if let (Some(url), Some(pasta)) = (&r.capa, capas) {
        match tocador::rede::baixar_pequeno(url, 8 * 1024 * 1024) {
            Ok(bytes) => {
                let destino = arquivo_da_capa(pasta, arquivo);
                if let Err(e) = std::fs::create_dir_all(pasta).and_then(|()| std::fs::write(&destino, bytes)) {
                    log::debug!("capa reconhecida não gravada: {e}");
                }
            }
            Err(e) => log::debug!("capa reconhecida não baixada: {e}"),
        }
    }
    Ok(Some(Etiqueta {
        titulo: r.titulo,
        artista: r.artista,
        album: r.album.unwrap_or_default(),
        isrc: r.isrc,
        capa: r.capa,
    }))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cada_musica_tem_o_seu_arquivo_de_capa() {
        let pasta = Path::new("C:/dados/capas-reconhecidas");
        let a = arquivo_da_capa(pasta, Path::new("C:/m/faixa 01.mp3"));
        assert_eq!(a, arquivo_da_capa(pasta, Path::new("C:/m/faixa 01.mp3")));
        assert_ne!(a, arquivo_da_capa(pasta, Path::new("C:/m/faixa 02.mp3")));
        assert!(a.starts_with(pasta) && a.extension().is_some_and(|e| e == "img"));
    }

    #[test]
    fn desligado_nao_manda_e_um_arquivo_que_nao_abre_nao_e_reconhecido() {
        let mut e = Etiquetador::iniciar(None);
        let lista = vec![PathBuf::from("C:/não/existe.mp3")];
        let agora = Instant::now();
        assert_eq!(e.quadro(false, &lista, agora), None);
        assert!(!e.ocupado, "desligado, nada vai");
        assert_eq!(e.quadro(true, &lista, agora), None);
        assert!(e.ocupado);
        let mut guardar = None;
        for _ in 0..200 {
            guardar = e.quadro(true, &lista, agora);
            if guardar.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(guardar, Some((lista[0].clone(), None)), "não abre: guarda como não achou");
        assert!(!e.ocupado);
        // Já tentado nesta abertura: não vai de novo, mesmo na hora.
        assert_eq!(e.quadro(true, &lista, agora + ENTRE), None);
        assert!(!e.ocupado);
    }
}
