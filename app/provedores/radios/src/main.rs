//! Provedor das rádios ao vivo (fase 3, parte 4), pelo Radio Browser: um diretório aberto e gratuito de rádios da
//! internet (api.radio-browser.info), como o Orpheon e o Prism usam.
//!
//! - Busca pelo nome e pelo gênero; Início com as mais ouvidas (no Brasil e no mundo) e por gênero.
//! - Tocar: o endereço da transmissão, marcado `ao_vivo` (o Player não a pré-analisa, não guarda o que passou e reabre
//!   a conexão que cai). O visual reage ao som de verdade, pelo Modo Escuta do próprio Player.
//!
//! `provedor-radios --teste "<busca>"` mostra as estações e o endereço da primeira, sem o Player.

mod conversao;

use conversao::SERVICO;
use provedores::{
    Apresentacao, Capacidade, Causa, CorpoDaResposta, CorpoDoPedido, Fonte, Identidade, Item, Prateleira, Servico,
    VERSAO_DO_PROTOCOLO, servir,
};
use serde_json::Value;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

/// O diretório pede um nome de programa no agente (genérico: nada da pessoa vai junto).
const AGENTE: &str = "Player/0.1";
/// O servidor de reserva, se a lista dos servidores não vier.
const RESERVA: &str = "de1.api.radio-browser.info";
/// As prateleiras de gênero do Início: o nome na tela e o gênero no diretório.
const GENEROS: [(&str, &str); 6] = [
    ("Pop", "pop"),
    ("Rock", "rock"),
    ("Eletrônica", "electronic"),
    ("Lo-fi", "lofi"),
    ("Jazz", "jazz"),
    ("Sertanejo", "sertanejo"),
];

struct Radios {
    agente: ureq::Agent,
    servidor: String,
}

fn erro_de(e: &str) -> CorpoDaResposta {
    CorpoDaResposta::erro_com(Causa::Rede, format!("o diretório de rádios não respondeu ({e})"))
}

impl Radios {
    fn novo() -> Result<Self, String> {
        let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
        let agente = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(10))
            .user_agent(AGENTE)
            .tls_connector(Arc::new(tls))
            .build();
        // A lista dos servidores do diretório (eles se revezam); sem ela, o de reserva.
        let servidor = agente
            .get("https://all.api.radio-browser.info/json/servers")
            .call()
            .ok()
            .and_then(|r| r.into_string().ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_array()?.iter().find_map(|s| s.get("name")?.as_str().map(str::to_string)))
            .unwrap_or_else(|| RESERVA.to_string());
        Ok(Self { agente, servidor })
    }

    fn json(&self, caminho: &str, consulta: &[(&str, &str)]) -> Result<Value, String> {
        let mut pedido = self.agente.get(&format!("https://{}{caminho}", self.servidor));
        for (k, v) in consulta {
            pedido = pedido.query(k, v);
        }
        let resposta = pedido.call().map_err(|e| e.to_string())?;
        let mut texto = String::new();
        resposta.into_reader().take(8 * 1024 * 1024).read_to_string(&mut texto).map_err(|e| e.to_string())?;
        serde_json::from_str(&texto).map_err(|e| e.to_string())
    }

    /// As estações de uma consulta, das mais ouvidas para as menos (as que estão fora do ar já vêm de fora).
    fn lista(&self, caminho: &str, consulta: &[(&str, &str)], limite: usize) -> Result<Vec<provedores::Faixa>, String> {
        let pedir = (limite * 2).to_string();
        let mut q: Vec<(&str, &str)> =
            vec![("hidebroken", "true"), ("order", "clickcount"), ("reverse", "true"), ("limit", &pedir)];
        q.extend_from_slice(consulta);
        self.json(caminho, &q).map(|v| conversao::estacoes(&v, limite))
    }

    /// A busca pelo nome e pelo gênero, sem repetir.
    fn buscar(&self, texto: &str, limite: u32) -> CorpoDaResposta {
        let limite = limite.clamp(1, 50) as usize;
        let por_nome = self.lista("/json/stations/search", &[("name", texto)], limite);
        let por_genero = self.lista("/json/stations/search", &[("tag", texto)], limite);
        if let (Err(e), Err(_)) = (&por_nome, &por_genero) {
            return erro_de(e);
        }
        let mut vistos = std::collections::HashSet::new();
        let itens = [por_nome, por_genero]
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| vistos.insert(f.id.clone()))
            .take(limite)
            .map(Item::Faixa)
            .collect();
        CorpoDaResposta::itens(itens)
    }

    /// O Início: as mais ouvidas no Brasil e no mundo e uma prateleira por gênero (pedidas ao mesmo tempo).
    fn inicio(&self) -> CorpoDaResposta {
        let mut pedidos: Vec<(String, String)> = vec![
            ("Mais ouvidas no Brasil".into(), "/json/stations/bycountrycodeexact/BR".into()),
            ("Mais ouvidas no mundo".into(), "/json/stations/search".into()),
        ];
        for (nome, genero) in GENEROS {
            pedidos.push((nome.into(), format!("/json/stations/bytagexact/{genero}")));
        }
        let respostas: Vec<(String, Result<Vec<provedores::Faixa>, String>)> = std::thread::scope(|s| {
            let fios: Vec<_> = pedidos
                .iter()
                .map(|(nome, caminho)| (nome.clone(), s.spawn(move || self.lista(caminho, &[], 20))))
                .collect();
            fios.into_iter()
                .map(|(nome, f)| (nome, f.join().unwrap_or_else(|_| Err("o pedido parou no meio".into()))))
                .collect()
        });
        let mut erro = None;
        let prateleiras: Vec<Prateleira> = respostas
            .into_iter()
            .filter_map(|(titulo, r)| match r {
                Ok(f) if !f.is_empty() => Some(Prateleira {
                    titulo,
                    itens: f.into_iter().map(Item::Faixa).collect(),
                    ..Prateleira::default()
                }),
                Ok(_) => None,
                Err(e) => {
                    erro.get_or_insert(e);
                    None
                }
            })
            .collect();
        match (prateleiras.is_empty(), erro) {
            (true, Some(e)) => erro_de(&e),
            _ => CorpoDaResposta::Prateleiras { prateleiras },
        }
    }

    /// O endereço da transmissão. Pedir pelo `/json/url` conta um clique para a rádio no diretório, como ele pede.
    fn resolver(&self, id: &str) -> CorpoDaResposta {
        let estacao = match self.json(&format!("/json/stations/byuuid/{id}"), &[]) {
            Ok(v) => v.as_array().and_then(|a| a.first().cloned()),
            Err(e) => return erro_de(&e),
        };
        let Some(estacao) = estacao else {
            return CorpoDaResposta::erro_com(Causa::Indisponivel, "esta rádio saiu do diretório");
        };
        let Some(formato) = conversao::formato(&estacao) else {
            return CorpoDaResposta::erro_com(
                Causa::Indisponivel,
                "esta rádio transmite num formato que o Player não toca",
            );
        };
        let url = self
            .json(&format!("/json/url/{id}"), &[])
            .ok()
            .and_then(|v| v.get("url").and_then(Value::as_str).map(str::to_string))
            .or_else(|| estacao.get("url_resolved").and_then(Value::as_str).map(str::to_string))
            .filter(|u| !u.is_empty());
        let Some(url) = url else {
            return CorpoDaResposta::erro_com(Causa::Indisponivel, "esta rádio está sem endereço de transmissão");
        };
        CorpoDaResposta::Fonte(Fonte::Endereco {
            url,
            cabecalhos: Vec::new(),
            formato: Some(formato.into()),
            duracao_s: None,
            partes: Vec::new(),
            ao_vivo: true,
        })
    }
}

impl Servico for Radios {
    fn apresentacao(&self) -> Apresentacao {
        Apresentacao {
            nome: "Rádios".into(),
            servico: SERVICO.into(),
            versao: env!("CARGO_PKG_VERSION").into(),
            protocolo: VERSAO_DO_PROTOCOLO,
            capacidades: vec![Capacidade::Busca, Capacidade::Inicio, Capacidade::Audio],
            identidade: Some(Identidade {
                cor: Some(conversao::COR.into()),
                logo: Some(include_str!("logo.svg").into()),
            }),
            conta: None,
        }
    }

    fn atender(&mut self, pedido: CorpoDoPedido) -> CorpoDaResposta {
        match pedido {
            CorpoDoPedido::Buscar { texto, limite } => self.buscar(&texto, limite),
            CorpoDoPedido::Inicio => self.inicio(),
            CorpoDoPedido::Resolver { faixa } => self.resolver(&faixa),
            outro => CorpoDaResposta::erro(format!("o provedor de rádios não sabe responder {outro:?}")),
        }
    }
}

fn main() {
    let mut radios = match Radios::novo() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("o provedor de rádios não abriu: {e}");
            std::process::exit(1);
        }
    };
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--teste") {
        let texto = args.get(i + 1).map_or("lofi", String::as_str);
        let CorpoDaResposta::Itens { itens, .. } = radios.buscar(texto, 10) else { return println!("a busca falhou") };
        for f in itens.iter().filter_map(Item::faixa) {
            println!("{}  {} — {}", f.id, f.titulo, f.artistas_juntos());
        }
        if let Some(f) = itens.iter().find_map(Item::faixa) {
            println!("{:?}", radios.resolver(&f.id));
        }
        return;
    }
    if let Err(e) = servir(std::io::stdin().lock(), std::io::stdout(), &mut radios) {
        eprintln!("radios: {e}");
    }
}
