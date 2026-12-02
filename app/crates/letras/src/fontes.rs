//! As fontes de letra, perguntadas em cadeia, como o MixMusic faz (conferido no código dele em 23/11/2026):
//!
//! 1. **Better Lyrics** (`api.betterlyrics.org/getLyrics`): só letras palavra por palavra, em TTML; precisa do
//!    título, do artista, do álbum e da duração.
//! 2. **Unison** (`unison.betterlyrics.org/lyrics`): base aberta e comunitária, muita coisa palavra por palavra;
//!    pelo id do vídeo do YouTube (quando a faixa é do YouTube Music) ou pelo título e artista. TTML, LRC ou texto.
//! 3. **LRCLIB**: por linha (às vezes por palavra), pelo título, artista, álbum e duração.
//!
//! A cadeia para na primeira letra sincronizada. Com "preferir palavra por palavra", segue até achar uma palavra
//! por palavra (e fica com a melhor que achou). Uma fonte fora do ar não para a cadeia; só quando todas falham
//! por rede a resposta é "sem internet".

use crate::lrclib::{Cliente, MAXIMO_DA_RESPOSTA, Pedido};
use crate::ttml::{por_palavra, ttml_para_lrc};
use nucleo::{Erro, Resultado};
use serde::{Deserialize, Serialize};
use std::io::Read;

const BETTER_LYRICS: &str = "https://api.betterlyrics.org";
const UNISON: &str = "https://unison.betterlyrics.org";
/// O máximo que a cadeia espera por uma fonte nova.
const PRAZO_CURTO: std::time::Duration = std::time::Duration::from_secs(3);

/// Uma fonte de letra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fonte {
    BetterLyrics,
    Unison,
    /// A letra do próprio Spotify (pelo provedor dele, com a sessão).
    Spotify,
    /// AMLL TTML DB: letras feitas à mão, sílaba por sílaba, pelo id da faixa no Spotify ou no NetEase.
    Amll,
    Lrclib,
    Netease,
    Qq,
    Kugou,
    /// A letra em texto do YouTube Music (pelo provedor).
    YoutubeMusic,
    /// As legendas escritas por gente do vídeo no YouTube (pelo provedor do YouTube Music).
    Legendas,
    /// O texto do Genius (sem tempos) e, à parte, os significados.
    Genius,
}

impl Fonte {
    /// Na ordem padrão.
    pub const TODAS: [Fonte; 11] = [
        Self::BetterLyrics,
        Self::Unison,
        Self::Spotify,
        Self::Amll,
        Self::Lrclib,
        Self::Netease,
        Self::Qq,
        Self::Kugou,
        Self::YoutubeMusic,
        Self::Legendas,
        Self::Genius,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::BetterLyrics => "Better Lyrics",
            Self::Unison => "Unison",
            Self::Spotify => "Spotify",
            Self::Amll => "AMLL TTML DB",
            Self::Lrclib => "LRCLIB",
            Self::Netease => "NetEase",
            Self::Qq => "QQ Música",
            Self::Kugou => "KuGou",
            Self::YoutubeMusic => "YouTube Music",
            Self::Legendas => "Legendas do YouTube",
            Self::Genius => "Genius",
        }
    }

    /// O nome guardado no banco (o mesmo dos ajustes).
    pub fn chave(self) -> &'static str {
        match self {
            Self::BetterLyrics => "better-lyrics",
            Self::Unison => "unison",
            Self::Spotify => "spotify",
            Self::Amll => "amll",
            Self::Lrclib => "lrclib",
            Self::Netease => "netease",
            Self::Qq => "qq",
            Self::Kugou => "kugou",
            Self::YoutubeMusic => "youtube-music",
            Self::Legendas => "legendas-youtube",
            Self::Genius => "genius",
        }
    }

    pub fn da_chave(chave: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|f| f.chave() == chave)
    }

    /// Quem pergunta é o Player, ao provedor do serviço (que tem a sessão): este crate não sabe pedir.
    pub fn do_provedor(self) -> bool {
        matches!(self, Self::Spotify | Self::YoutubeMusic | Self::Legendas)
    }
}

/// Uma letra achada numa fonte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Achada {
    /// LRC (com palavras, quando a fonte tem).
    pub sincronizada: Option<String>,
    pub simples: Option<String>,
    pub instrumental: bool,
    pub fonte: Option<Fonte>,
    /// O idioma, quando a fonte diz (código como "en", "pt", "ja").
    pub idioma: Option<String>,
    /// As legendas escritas por gente que o vídeo tem (idioma e nome); vazio fora das legendas do YouTube.
    pub legendas: Vec<(String, String)>,
}

impl Achada {
    /// 3 = palavra por palavra; 2 = sincronizada por linha (ou instrumental); 1 = só o texto; 0 = nada.
    pub fn nota(&self) -> u8 {
        match &self.sincronizada {
            Some(l) if por_palavra(l) => 3,
            Some(l) if !crate::ler_lrc(l).is_empty() => 2,
            _ if self.instrumental => 2,
            _ if self.simples.as_deref().is_some_and(|s| !s.trim().is_empty()) => 1,
            _ => 0,
        }
    }

    /// Quantas linhas: as da sincronizada, senão as do texto.
    pub fn linhas(&self) -> usize {
        match self.sincronizada.as_deref().map(crate::ler_lrc).filter(|l| !l.is_empty()) {
            Some(l) => l.len(),
            None => self.simples.as_deref().map_or(0, |s| s.lines().filter(|l| !l.trim().is_empty()).count()),
        }
    }
}

/// O que uma fonte respondeu, para o menu de fontes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Respondeu {
    Achou { nota: u8, linhas: usize },
    NaoAchou,
    ForaDoAr,
}

/// O resultado da cadeia: a melhor letra, todas as achadas (para trocar sem rede) e o que cada fonte perguntada disse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cadeia {
    pub melhor: Option<Achada>,
    pub achadas: Vec<Achada>,
    pub respostas: Vec<(Fonte, Respondeu)>,
}

/// Quanto uma fonte fica de lado depois de um 429: o `Retry-After` dela (em segundos), com piso de 1 minuto e teto de
/// 1 hora (o MixMusic faz igual).
pub(crate) fn espera_do_429(retry_after: Option<&str>) -> std::time::Duration {
    let s = retry_after.and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(60);
    std::time::Duration::from_secs(s.clamp(60, 3600))
}

impl Cliente {
    /// Manda o pedido de uma fonte, se ela não estiver de lado, e lê o código e o corpo. Um 429 põe a fonte de lado.
    pub(crate) fn chamar(
        &self,
        fonte: Fonte,
        pedido: ureq::Request,
        formulario: Option<&[(&str, &str)]>,
    ) -> Resultado<(u16, String)> {
        let mut descanso = self.descanso.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(ate) = descanso.get(&fonte).copied() {
            if std::time::Instant::now() < ate {
                return Err(Erro::Rede(format!("{} pediu um tempo", fonte.nome())));
            }
            descanso.remove(&fonte);
        }
        drop(descanso);
        let resposta = match formulario {
            Some(campos) => pedido.send_form(campos),
            None => pedido.call(),
        };
        if let Err(ureq::Error::Status(429, r)) = &resposta {
            let espera = espera_do_429(r.header("Retry-After"));
            log::debug!("{} pediu um tempo: {} s", fonte.nome(), espera.as_secs());
            self.descanso
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(fonte, std::time::Instant::now() + espera);
            return Err(Erro::Rede(format!("{} pediu um tempo", fonte.nome())));
        }
        ler(resposta, fonte.nome())
    }
}

/// O corpo e o código da resposta (os códigos de erro também trazem corpo na Unison).
fn ler(resposta: Result<ureq::Response, ureq::Error>, quem: &str) -> Resultado<(u16, String)> {
    let r = match resposta {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => return Err(Erro::Rede(format!("{quem}: {e}"))),
    };
    let codigo = r.status();
    let mut corpo = String::new();
    r.into_reader()
        .take(MAXIMO_DA_RESPOSTA)
        .read_to_string(&mut corpo)
        .map_err(|e| Erro::Rede(format!("{quem}: {e}")))?;
    Ok((codigo, corpo))
}

/// Uma letra no formato que a fonte diz (`ttml`, `lrc`, `plain` ou `texto`), ou no que parece quando diz outro.
pub fn achada_do_formato(texto: &str, formato: &str) -> Achada {
    let aparado = texto.trim();
    let formato = match formato {
        "ttml" | "lrc" | "plain" => formato,
        "texto" => "plain",
        _ if aparado.starts_with('<') => "ttml",
        _ if aparado.starts_with('[') && !crate::ler_lrc(aparado).is_empty() => "lrc",
        _ => "plain",
    };
    let sincronizada = match formato {
        "ttml" => ttml_para_lrc(texto),
        "lrc" => Some(texto.to_string()).filter(|l| !crate::ler_lrc(l).is_empty()),
        _ => None,
    };
    let simples = (sincronizada.is_none() && formato == "plain").then(|| texto.to_string());
    Achada { sincronizada, simples, ..Default::default() }
}

impl Cliente {
    /// Better Lyrics: só letras palavra por palavra. `Ok(None)` quando não tem (ou falta o álbum ou a duração).
    pub fn better_lyrics(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        let Some(d) = p.duracao_s.filter(|d| d.is_finite() && *d > 0.0) else { return Ok(None) };
        if p.titulo.is_empty() || p.artista.is_empty() || p.album.is_empty() {
            return Ok(None);
        }
        let pedido = self
            .agente
            .get(&format!("{BETTER_LYRICS}/getLyrics"))
            .query("s", &p.titulo)
            .query("a", &p.artista)
            .query("al", &p.album)
            .query("d", &format!("{}", d.round() as i64))
            .timeout(PRAZO_CURTO);
        let (codigo, corpo) = self.chamar(Fonte::BetterLyrics, pedido, None)?;
        match codigo {
            200 => {}
            // 401: uma música que ela não guardou (precisaria de chave para buscar).
            401 | 404 | 422 => return Ok(None),
            outro => return Err(Erro::Rede(format!("a Better Lyrics respondeu {outro}"))),
        }
        #[derive(Deserialize)]
        struct Resposta {
            #[serde(default)]
            ttml: String,
        }
        let r: Resposta = serde_json::from_str(&corpo).map_err(|e| Erro::Rede(format!("Better Lyrics: {e}")))?;
        let lrc = ttml_para_lrc(&r.ttml).filter(|l| por_palavra(l));
        Ok(lrc.map(|l| Achada { sincronizada: Some(l), fonte: Some(Fonte::BetterLyrics), ..Default::default() }))
    }

    /// Unison: pelo id do vídeo (faixa do YouTube Music) ou pelo título e artista.
    pub fn unison(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        let mut pedido = self.agente.get(&format!("{UNISON}/lyrics"));
        if let Some(v) = p.video_id.as_deref().filter(|v| !v.is_empty()) {
            pedido = pedido.query("v", v);
        } else if !p.titulo.is_empty() && !p.artista.is_empty() {
            pedido = pedido.query("song", &p.titulo).query("artist", &p.artista);
            if !p.album.is_empty() {
                pedido = pedido.query("album", &p.album);
            }
            if let Some(d) = p.duracao_s.filter(|d| d.is_finite() && *d > 0.0) {
                pedido = pedido.query("duration", &format!("{}", d.round() as i64));
            }
        } else {
            return Ok(None);
        }
        let (codigo, corpo) = self.chamar(Fonte::Unison, pedido.timeout(PRAZO_CURTO), None)?;
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Dados {
            lyrics: String,
            format: String,
            language: String,
        }
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Resposta {
            success: bool,
            code: String,
            data: Dados,
        }
        let r: Resposta = serde_json::from_str(&corpo).unwrap_or_default();
        if codigo == 404 && r.code == "NOT_FOUND" {
            return Ok(None);
        }
        if codigo != 200 {
            return Err(Erro::Rede(format!("a Unison respondeu {codigo}")));
        }
        if !r.success || r.data.lyrics.trim().is_empty() {
            return Ok(None);
        }
        let mut achada = achada_do_formato(&r.data.lyrics, &r.data.format);
        if achada.nota() == 0 {
            return Ok(None);
        }
        achada.fonte = Some(Fonte::Unison);
        achada.idioma = Some(r.data.language).filter(|l| !l.is_empty());
        Ok(Some(achada))
    }

    /// LRCLIB, no formato das outras fontes.
    pub fn lrclib(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        Ok(self.buscar(p)?.map(|r| Achada {
            sincronizada: r.synced_lyrics.filter(|s| !s.trim().is_empty()),
            simples: r.plain_lyrics.filter(|s| !s.trim().is_empty()),
            instrumental: r.instrumental,
            fonte: Some(Fonte::Lrclib),
            ..Default::default()
        }))
    }

    /// Pergunta às fontes de `ordem`, uma por vez (ver o começo do módulo).
    pub fn em_cadeia(&self, p: &Pedido, ordem: &[Fonte], preferir_palavra: bool) -> Resultado<Cadeia> {
        em_cadeia(|f| self.perguntar(f, p), ordem, preferir_palavra)
    }

    /// Pergunta a uma fonte só. As do provedor respondem "não tem" aqui: quem pergunta a elas é o Player.
    pub fn perguntar(&self, f: Fonte, p: &Pedido) -> Resultado<Option<Achada>> {
        match f {
            Fonte::BetterLyrics => self.better_lyrics(p),
            Fonte::Unison => self.unison(p),
            Fonte::Lrclib => self.lrclib(p),
            Fonte::Netease => self.netease(p),
            Fonte::Qq => self.qq(p),
            Fonte::Kugou => self.kugou(p),
            Fonte::Amll => self.amll(p),
            Fonte::Genius => self.genius(p),
            _ => Ok(None),
        }
    }
}

const AMLL: &str = "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/refs/heads/main";

/// O arquivo de uma letra na AMLL TTML DB: a pasta é a do serviço (`spotify-lyrics`, `ncm-lyrics`) e o nome, o id da
/// faixa nele. A parte escrita pelos voluntários é CC0; o crédito diz "AMLL TTML DB", como o repositório pede.
pub(crate) fn endereco_da_amll(pasta: &str, id: &str) -> String {
    format!("{AMLL}/{pasta}/{id}.ttml")
}

impl Cliente {
    /// AMLL TTML DB: pelo id do Spotify e, sem ele ou sem achar, pelo id do NetEase.
    pub fn amll(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        let mut tentativas: Vec<(&str, String)> = Vec::new();
        if let Some(id) = p.spotify_id.as_deref().filter(|i| !i.is_empty()) {
            tentativas.push(("spotify-lyrics", id.to_string()));
        }
        for (pasta, id) in tentativas {
            if let Some(a) = self.amll_em(pasta, &id)? {
                return Ok(Some(a));
            }
        }
        match self.netease_id(p)? {
            Some(id) => self.amll_em("ncm-lyrics", &id.to_string()),
            None => Ok(None),
        }
    }

    fn amll_em(&self, pasta: &str, id: &str) -> Resultado<Option<Achada>> {
        let (codigo, corpo) =
            self.chamar(Fonte::Amll, self.agente.get(&endereco_da_amll(pasta, id)).timeout(PRAZO_CURTO), None)?;
        match codigo {
            200 => Ok(ttml_para_lrc(&corpo).filter(|l| !crate::ler_lrc(l).is_empty()).map(|l| Achada {
                sincronizada: Some(l),
                fonte: Some(Fonte::Amll),
                ..Default::default()
            })),
            404 => Ok(None),
            outro => Err(Erro::Rede(format!("a AMLL respondeu {outro}"))),
        }
    }
}

/// A cadeia em si, com a pergunta a cada fonte vinda de fora (para testar sem rede).
pub fn em_cadeia(
    mut perguntar: impl FnMut(Fonte) -> Resultado<Option<Achada>>,
    ordem: &[Fonte],
    preferir_palavra: bool,
) -> Resultado<Cadeia> {
    let mut cadeia = Cadeia::default();
    let mut ultima_falha: Option<Erro> = None;
    let mut alguma_respondeu = false;
    for &f in ordem {
        match perguntar(f) {
            Ok(Some(a)) if a.nota() > 0 => {
                alguma_respondeu = true;
                cadeia.respostas.push((f, Respondeu::Achou { nota: a.nota(), linhas: a.linhas() }));
                if melhor_que(&a, cadeia.melhor.as_ref()) {
                    cadeia.melhor = Some(a.clone());
                }
                cadeia.achadas.push(a);
            }
            Ok(_) => {
                alguma_respondeu = true;
                cadeia.respostas.push((f, Respondeu::NaoAchou));
            }
            Err(e) => {
                log::debug!("{} não respondeu: {e}", f.nome());
                cadeia.respostas.push((f, Respondeu::ForaDoAr));
                ultima_falha = Some(e);
            }
        }
        let nota = cadeia.melhor.as_ref().map_or(0, Achada::nota);
        if nota == 3 || (nota == 2 && !preferir_palavra) {
            break;
        }
    }
    match ultima_falha {
        Some(e) if !alguma_respondeu => Err(e),
        _ => Ok(cadeia),
    }
}

/// A nota maior ganha; de duas só de texto, a mais longa.
fn melhor_que(nova: &Achada, atual: Option<&Achada>) -> bool {
    let Some(atual) = atual else { return true };
    match nova.nota().cmp(&atual.nota()) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Equal => nova.nota() == 1 && nova.linhas() > atual.linhas(),
        std::cmp::Ordering::Less => false,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    fn por_palavra_achada(f: Fonte) -> Achada {
        Achada {
            sincronizada: Some("[00:01.00]<00:01.00>uma <00:01.50>linha".into()),
            fonte: Some(f),
            ..Default::default()
        }
    }
    fn por_linha(f: Fonte) -> Achada {
        Achada { sincronizada: Some("[00:01.00]uma linha".into()), fonte: Some(f), ..Default::default() }
    }
    fn so_texto(f: Fonte) -> Achada {
        Achada { simples: Some("uma linha".into()), fonte: Some(f), ..Default::default() }
    }

    #[test]
    fn ordem_padrao_e_chaves() {
        assert_eq!(Fonte::TODAS.len(), 11);
        assert_eq!(Fonte::da_chave("legendas-youtube"), Some(Fonte::Legendas));
        for f in Fonte::TODAS {
            assert_eq!(Fonte::da_chave(f.chave()), Some(f), "{}", f.nome());
        }
        assert!(Fonte::Spotify.do_provedor() && Fonte::YoutubeMusic.do_provedor() && Fonte::Legendas.do_provedor());
        assert!(!Fonte::Netease.do_provedor() && !Fonte::Lrclib.do_provedor());
    }

    #[test]
    fn a_cadeia_anota_cada_resposta() {
        let duas = Achada {
            sincronizada: Some(
                "[00:01.00]uma
[00:02.00]outra"
                    .into(),
            ),
            fonte: Some(Fonte::Spotify),
            ..Default::default()
        };
        let ordem = [Fonte::BetterLyrics, Fonte::Unison, Fonte::Spotify, Fonte::Lrclib];
        let c = em_cadeia(
            |f| match f {
                Fonte::BetterLyrics => Ok(None),
                Fonte::Unison => Err(Erro::Rede("fora".into())),
                _ => Ok(Some(duas.clone())),
            },
            &ordem,
            false,
        )
        .expect("respondeu");
        assert_eq!(
            c.respostas,
            vec![
                (Fonte::BetterLyrics, Respondeu::NaoAchou),
                (Fonte::Unison, Respondeu::ForaDoAr),
                (Fonte::Spotify, Respondeu::Achou { nota: 2, linhas: 2 }),
            ]
        );
        assert_eq!(c.melhor.and_then(|a| a.fonte), Some(Fonte::Spotify));
        assert_eq!(c.achadas.len(), 1);
    }

    #[test]
    fn de_duas_so_de_texto_fica_a_mais_longa() {
        let c = em_cadeia(
            |f| {
                Ok(Some(match f {
                    Fonte::Lrclib => Achada {
                        simples: Some(
                            "a
b"
                            .into(),
                        ),
                        fonte: Some(f),
                        ..Default::default()
                    },
                    _ => Achada {
                        simples: Some(
                            "a
b
c
d
e"
                            .into(),
                        ),
                        fonte: Some(f),
                        ..Default::default()
                    },
                }))
            },
            &[Fonte::Lrclib, Fonte::Genius],
            false,
        )
        .expect("respondeu");
        assert_eq!(c.melhor.and_then(|a| a.fonte), Some(Fonte::Genius));
    }

    #[test]
    fn endereco_da_amll_spotify_e_netease() {
        assert_eq!(
            endereco_da_amll("spotify-lyrics", "4uLU6hMCjMI75M1A2tKUQC"),
            "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/refs/heads/main/spotify-lyrics/4uLU6hMCjMI75M1A2tKUQC.ttml"
        );
        assert_eq!(
            endereco_da_amll("ncm-lyrics", "186016"),
            "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/refs/heads/main/ncm-lyrics/186016.ttml"
        );
    }

    #[test]
    fn espera_do_429_tem_piso_e_teto() {
        use std::time::Duration;
        assert_eq!(espera_do_429(Some("120")), Duration::from_secs(120));
        assert_eq!(espera_do_429(None), Duration::from_secs(60));
        assert_eq!(espera_do_429(Some("abc")), Duration::from_secs(60));
        assert_eq!(espera_do_429(Some("5")), Duration::from_secs(60), "piso de um minuto");
        assert_eq!(espera_do_429(Some("99999")), Duration::from_secs(3600));
    }

    #[test]
    fn notas() {
        assert_eq!(por_palavra_achada(Fonte::Unison).nota(), 3);
        assert_eq!(por_linha(Fonte::Lrclib).nota(), 2);
        assert_eq!(so_texto(Fonte::Lrclib).nota(), 1);
        assert_eq!(Achada { instrumental: true, ..Default::default() }.nota(), 2);
        assert_eq!(Achada::default().nota(), 0);
    }

    #[test]
    fn para_na_primeira_sincronizada_ou_segue_atras_da_palavra_por_palavra() {
        let mut perguntadas = Vec::new();
        let r = em_cadeia(
            |f| {
                perguntadas.push(f);
                Ok(match f {
                    Fonte::BetterLyrics => None,
                    Fonte::Unison => Some(por_linha(f)),
                    _ => Some(por_palavra_achada(f)),
                })
            },
            &[Fonte::BetterLyrics, Fonte::Unison, Fonte::Lrclib],
            false,
        );
        assert_eq!(r.ok().and_then(|c| c.melhor).and_then(|a| a.fonte), Some(Fonte::Unison));
        assert_eq!(perguntadas, vec![Fonte::BetterLyrics, Fonte::Unison], "parou na sincronizada");

        let r = em_cadeia(
            |f| Ok(if f == Fonte::Lrclib { Some(por_palavra_achada(f)) } else { Some(por_linha(f)) }),
            &[Fonte::BetterLyrics, Fonte::Unison, Fonte::Lrclib],
            true,
        );
        assert_eq!(
            r.ok().and_then(|c| c.melhor).and_then(|a| a.fonte),
            Some(Fonte::Lrclib),
            "preferindo palavra por palavra"
        );

        // Uma fonte que só tem texto não para a cadeia; a sincronizada de depois ganha.
        let r = em_cadeia(
            |f| Ok(if f == Fonte::BetterLyrics { Some(so_texto(f)) } else { Some(por_linha(f)) }),
            &[Fonte::BetterLyrics, Fonte::Unison, Fonte::Lrclib],
            false,
        );
        assert_eq!(r.ok().and_then(|c| c.melhor).and_then(|a| a.fonte), Some(Fonte::Unison));
    }

    #[test]
    fn fonte_fora_do_ar_nao_para_a_cadeia() {
        let r = em_cadeia(
            |f| if f == Fonte::Lrclib { Ok(Some(por_linha(f))) } else { Err(Erro::Rede("fora do ar".into())) },
            &[Fonte::BetterLyrics, Fonte::Unison, Fonte::Lrclib],
            false,
        );
        assert_eq!(r.ok().and_then(|c| c.melhor).and_then(|a| a.fonte), Some(Fonte::Lrclib));
        // Todas fora do ar: sem internet.
        assert!(
            em_cadeia(|_| Err(Erro::Rede("x".into())), &[Fonte::BetterLyrics, Fonte::Unison, Fonte::Lrclib], false)
                .is_err()
        );
        // Uma respondeu "não tem" e as outras falharam: não tem.
        let r = em_cadeia(
            |f| if f == Fonte::Unison { Ok(None) } else { Err(Erro::Rede("x".into())) },
            &[Fonte::BetterLyrics, Fonte::Unison, Fonte::Lrclib],
            false,
        );
        assert!(matches!(r, Ok(Cadeia { melhor: None, .. })));
        // Nenhuma fonte ligada: nada.
        assert!(matches!(em_cadeia(|_| Ok(None), &[], false), Ok(Cadeia { melhor: None, .. })));
    }

    #[test]
    fn formatos_da_unison() {
        let ttml = r#"<tt><body><div><p begin="1.0"><span begin="1.0" end="1.5">oi</span></p></div></body></tt>"#;
        assert_eq!(achada_do_formato(ttml, "ttml").nota(), 3);
        assert_eq!(achada_do_formato(ttml, "desconhecido").nota(), 3, "parece TTML");
        assert_eq!(achada_do_formato("[00:01.00]linha", "lrc").nota(), 2);
        assert_eq!(achada_do_formato("[00:01.00]linha", "").nota(), 2, "parece LRC");
        assert_eq!(achada_do_formato("só texto", "plain").nota(), 1);
        assert_eq!(achada_do_formato("só texto", "texto").nota(), 1);
        assert_eq!(achada_do_formato("[ar:etiqueta sem linhas]", "lrc").nota(), 0);
        assert_eq!(Fonte::da_chave("unison"), Some(Fonte::Unison));
        assert_eq!(Fonte::da_chave("outra"), None);
    }
}
