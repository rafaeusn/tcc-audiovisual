//! NetEase, QQ Música e KuGou: as bases chinesas, as melhores para música asiática. Os endereços e o jeito de escolher
//! a versão certa (pela duração) seguem o limusic (`src-tauri/src/lyrics.rs`, GPL-3, lido em 29/11/2026): a primeira
//! resposta da busca muitas vezes é outra versão (um remix, uma edição de rádio), e só a duração separa.

use crate::fontes::{Achada, Fonte};
use crate::lrclib::{Cliente, Pedido};
use base64::Engine;
use nucleo::{Erro, Resultado};
use serde_json::Value;
use std::time::Duration;

/// Quanto a duração de um candidato pode se afastar da nossa (em segundos) e ainda ser a mesma gravação.
const FOLGA_DA_DURACAO_S: f64 = 8.0;
/// Cada pedido a estas bases: a cadeia não espera mais do que isso por uma fonte.
const PRAZO: Duration = Duration::from_secs(3);
const NETEASE: &str = "https://music.163.com";
const QQ: &str = "https://c.y.qq.com";

/// Os candidatos até [`FOLGA_DA_DURACAO_S`] da nossa duração, do mais perto ao mais longe; os sem duração vêm por
/// último, mas não saem (se a base mudar o nome do campo, a busca piora em vez de parar). Sem a nossa, todos, na ordem
/// da busca.
pub(crate) fn pela_duracao<T>(nossa: Option<f64>, candidatos: &[T], duracao: impl Fn(&T) -> Option<f64>) -> Vec<&T> {
    let Some(nossa) = nossa.filter(|d| d.is_finite() && *d > 0.0) else { return candidatos.iter().collect() };
    let mut perto: Vec<(f64, &T)> = candidatos
        .iter()
        .map(|c| (duracao(c).map_or(f64::INFINITY, |d| (d - nossa).abs()), c))
        .filter(|(d, _)| *d <= FOLGA_DA_DURACAO_S || d.is_infinite())
        .collect();
    perto.sort_by(|a, b| a.0.total_cmp(&b.0));
    perto.into_iter().map(|(_, c)| c).collect()
}

/// O candidato de duração mais perto da nossa (ver [`pela_duracao`]).
pub(crate) fn melhor_pela_duracao<T>(
    nossa: Option<f64>,
    candidatos: &[T],
    duracao: impl Fn(&T) -> Option<f64>,
) -> Option<&T> {
    pela_duracao(nossa, candidatos, duracao).into_iter().next()
}

/// Um LRC que tem pelo menos uma linha com tempo (só etiquetas como `[ar:]` não conta).
fn lrc_que_vale(texto: &str) -> Option<String> {
    Some(texto.trim().to_string()).filter(|t| !crate::ler_lrc(t).is_empty())
}

/// Os ids e as durações (em segundos) da busca do NetEase (`result.songs`, duração em milissegundos).
pub(crate) fn ids_do_netease(json: &Value) -> Vec<(u64, Option<f64>)> {
    json.pointer("/result/songs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s.get("id")?.as_u64()?, s.get("duration").and_then(Value::as_f64).map(|d| d / 1000.0))))
        .collect()
}

pub(crate) fn lrc_do_netease(json: &Value) -> Option<String> {
    lrc_que_vale(json.pointer("/lrc/lyric")?.as_str()?)
}

pub(crate) fn mids_do_qq(json: &Value) -> Vec<String> {
    json.pointer("/data/song/itemlist")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| Some(s.get("mid")?.as_str()?.to_string()))
        .collect()
}

/// Os candidatos do detalhe do QQ (`data[]`, a duração em segundos no `interval`).
pub(crate) fn candidatos_do_qq(json: &Value) -> Vec<(String, Option<f64>)> {
    json.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s.get("mid")?.as_str()?.to_string(), s.get("interval").and_then(Value::as_f64))))
        .collect()
}

/// A letra do QQ: às vezes em base64 mesmo pedindo sem, e com as entidades HTML do site.
pub(crate) fn lrc_do_qq(json: &Value) -> Option<String> {
    let bruta = json.get("lyric")?.as_str()?;
    let texto = base64::engine::general_purpose::STANDARD
        .decode(bruta)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_else(|| bruta.to_string());
    lrc_que_vale(&crate::texto::sem_entidades(&texto))
}

/// Os candidatos da busca do KuGou (`data.info[]`: `hash` e a duração em segundos). A busca do site
/// (`songsearch.kugou.com`, a que o limusic usa) respondia vazio em 02/12/2026; a do aplicativo de celular responde.
pub(crate) fn candidatos_do_kugou(json: &Value) -> Vec<(String, Option<f64>)> {
    json.pointer("/data/info")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s.get("hash")?.as_str()?.to_string(), s.get("duration").and_then(Value::as_f64))))
        .collect()
}

/// O LRC que o KuGou manda em base64.
pub(crate) fn lrc_do_kugou(base64: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(base64.trim()).ok()?;
    lrc_que_vale(&String::from_utf8(bytes).ok()?)
}

fn consulta(p: &Pedido) -> Option<String> {
    (!p.titulo.is_empty()).then(|| format!("{} {}", p.titulo, p.artista).trim().to_string())
}

fn achada(lrc: String, fonte: Fonte) -> Achada {
    Achada { sincronizada: Some(lrc), fonte: Some(fonte), ..Default::default() }
}

impl Cliente {
    /// O JSON de um pedido a estas bases; 404 é "não tem".
    fn json_de(&self, pedido: ureq::Request, fonte: Fonte) -> Resultado<Option<Value>> {
        let (codigo, corpo) = self.chamar(fonte, pedido.timeout(PRAZO), None)?;
        match codigo {
            200 => Ok(serde_json::from_str(&corpo).ok()),
            404 => Ok(None),
            outro => Err(Erro::Rede(format!("{} respondeu {outro}", fonte.nome()))),
        }
    }

    /// Os ids do NetEase que podem ser a música, do mais perto da nossa duração ao mais longe.
    fn netease_ids(&self, p: &Pedido) -> Resultado<Vec<u64>> {
        let Some(q) = consulta(p) else { return Ok(Vec::new()) };
        let pedido = self.agente.post(&format!("{NETEASE}/api/search/get")).set("Referer", "https://music.163.com/");
        let campos = [("s", q.as_str()), ("type", "1"), ("limit", "10"), ("offset", "0")];
        let (codigo, corpo) = self.chamar(Fonte::Netease, pedido.timeout(PRAZO), Some(&campos))?;
        if codigo != 200 {
            return Err(Erro::Rede(format!("o NetEase respondeu {codigo}")));
        }
        let json: Value = serde_json::from_str(&corpo).unwrap_or_default();
        let ids = ids_do_netease(&json);
        Ok(pela_duracao(p.duracao_s, &ids, |(_, d)| *d).into_iter().map(|(id, _)| *id).collect())
    }

    /// O id da música no NetEase (a AMLL também acha a letra por ele).
    pub fn netease_id(&self, p: &Pedido) -> Resultado<Option<u64>> {
        Ok(self.netease_ids(p)?.into_iter().next())
    }

    /// A letra do NetEase. Uma versão às vezes vem sem letra (a outra, de duração quase igual, tem): tenta até 3.
    pub fn netease(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        for id in self.netease_ids(p)?.into_iter().take(3) {
            let pedido = self
                .agente
                .get(&format!("{NETEASE}/api/song/lyric?id={id}&lv=1&kv=1&tv=-1"))
                .set("Referer", "https://music.163.com/");
            if let Some(lrc) = self.json_de(pedido, Fonte::Netease)?.as_ref().and_then(lrc_do_netease) {
                return Ok(Some(achada(lrc, Fonte::Netease)));
            }
        }
        Ok(None)
    }

    pub fn qq(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        let Some(q) = consulta(p) else { return Ok(None) };
        let qq = |url: String| self.agente.get(&url).set("Referer", "https://y.qq.com/");
        let busca = qq(format!("{QQ}/splcloud/fcgi-bin/smartbox_new.fcg")).query("format", "json").query("key", &q);
        let Some(busca) = self.json_de(busca, Fonte::Qq)? else { return Ok(None) };
        let mids = mids_do_qq(&busca);
        if mids.is_empty() {
            return Ok(None);
        }
        let detalhe = qq(format!("{QQ}/v8/fcg-bin/fcg_play_single_song.fcg?format=json&songmid={}", mids.join(",")));
        let Some(detalhe) = self.json_de(detalhe, Fonte::Qq)? else { return Ok(None) };
        let candidatos = candidatos_do_qq(&detalhe);
        let Some((mid, _)) = melhor_pela_duracao(p.duracao_s, &candidatos, |(_, d)| *d) else { return Ok(None) };
        let letra = qq(format!("{QQ}/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={mid}&format=json&nobase64=1"));
        Ok(self.json_de(letra, Fonte::Qq)?.as_ref().and_then(lrc_do_qq).map(|l| achada(l, Fonte::Qq)))
    }

    pub fn kugou(&self, p: &Pedido) -> Resultado<Option<Achada>> {
        let Some(q) = consulta(p) else { return Ok(None) };
        let busca = self
            .agente
            .get("https://mobilecdn.kugou.com/api/v3/search/song")
            .query("format", "json")
            .query("keyword", &q)
            .query("page", "1")
            .query("pagesize", "5");
        let Some(busca) = self.json_de(busca, Fonte::Kugou)? else { return Ok(None) };
        let candidatos = candidatos_do_kugou(&busca);
        let Some((hash, _)) = melhor_pela_duracao(p.duracao_s, &candidatos, |(_, d)| *d) else { return Ok(None) };
        let achar = self.agente.get(&format!("https://krcs.kugou.com/search?ver=1&man=yes&client=mobi&hash={hash}"));
        let Some(achado) = self.json_de(achar, Fonte::Kugou)? else { return Ok(None) };
        let (Some(id), Some(chave)) = (
            achado.pointer("/candidates/0/id").and_then(Value::as_str),
            achado.pointer("/candidates/0/accesskey").and_then(Value::as_str),
        ) else {
            return Ok(None);
        };
        let baixar = self
            .agente
            .get(&format!("https://lyrics.kugou.com/download?ver=1&client=pc&id={id}&accesskey={chave}&fmt=lrc"));
        let Some(letra) = self.json_de(baixar, Fonte::Kugou)? else { return Ok(None) };
        Ok(letra.get("content").and_then(Value::as_str).and_then(lrc_do_kugou).map(|l| achada(l, Fonte::Kugou)))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn escolhe_pela_duracao() {
        let candidatos = [263.0, 231.0, 300.0];
        let d = |x: &f64| Some(*x);
        assert_eq!(melhor_pela_duracao(Some(233.0), &candidatos, d), Some(&231.0));
        assert_eq!(melhor_pela_duracao(None, &candidatos, d), Some(&263.0), "sem a nossa, o primeiro");
        assert_eq!(melhor_pela_duracao(Some(100.0), &candidatos, d), None, "todos longe demais");
        let sem_duracao = [None, Some(240.0)];
        assert_eq!(melhor_pela_duracao(Some(233.0), &sem_duracao, |x| *x), Some(&Some(240.0)));
        assert_eq!(melhor_pela_duracao(Some(100.0), &sem_duracao, |x| *x), Some(&None), "sem duração fica por último");
    }

    #[test]
    fn ordena_pela_duracao() {
        let candidatos = [263.0, 231.0, 300.0, 234.0];
        let d = |x: &f64| Some(*x);
        assert_eq!(pela_duracao(Some(233.0), &candidatos, d), vec![&234.0, &231.0], "só os de perto, do mais perto");
        assert_eq!(pela_duracao(None, &candidatos, d).len(), 4, "sem a nossa, na ordem da busca");
    }

    #[test]
    fn netease_le_a_busca_e_a_letra() {
        let busca = json!({"result": {"songs": [
            {"id": 11, "name": "Música", "duration": 263000},
            {"id": 22, "name": "Música", "duration": 231000}
        ]}});
        assert_eq!(ids_do_netease(&busca), vec![(11, Some(263.0)), (22, Some(231.0))]);
        let letra = json!({"lrc": {"lyric": "[00:01.00]linha de teste\n[00:03.00]outra linha"}});
        assert_eq!(lrc_do_netease(&letra).as_deref(), Some("[00:01.00]linha de teste\n[00:03.00]outra linha"));
        assert_eq!(lrc_do_netease(&json!({"nolyric": true})), None);
    }

    #[test]
    fn qq_le_a_letra() {
        let sugestoes = json!({"data": {"song": {"itemlist": [{"mid": "abc"}, {"mid": "def"}]}}});
        assert_eq!(mids_do_qq(&sugestoes), vec!["abc".to_string(), "def".to_string()]);
        let detalhe = json!({"data": [{"mid": "abc", "interval": 263}, {"mid": "def", "interval": 231}]});
        assert_eq!(
            candidatos_do_qq(&detalhe),
            vec![("abc".to_string(), Some(263.0)), ("def".to_string(), Some(231.0))]
        );
        // A letra vem com as entidades HTML do site (`&#58;` é dois-pontos).
        let letra = json!({"lyric": "[00&#58;01.00]linha de teste"});
        assert_eq!(lrc_do_qq(&letra).as_deref(), Some("[00:01.00]linha de teste"));
    }

    #[test]
    fn kugou_decodifica_o_base64() {
        let busca = json!({"data": {"total": 1, "info": [{"hash": "H1", "duration": 231}]}});
        assert_eq!(candidatos_do_kugou(&busca), vec![("H1".to_string(), Some(231.0))]);
        // "[00:01.00]linha de teste" em base64.
        assert_eq!(lrc_do_kugou("WzAwOjAxLjAwXWxpbmhhIGRlIHRlc3Rl").as_deref(), Some("[00:01.00]linha de teste"));
        assert_eq!(lrc_do_kugou("não é base64"), None);
    }

    #[test]
    fn lrc_vazio_nao_conta() {
        assert_eq!(lrc_do_netease(&json!({"lrc": {"lyric": "[ar:alguém]\n[ti:algo]"}})), None);
        assert_eq!(lrc_do_qq(&json!({"lyric": ""})), None);
    }
}
