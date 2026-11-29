//! O rádio no `Player`: "Tocar rádio" (de uma faixa ou de um artista) e o rádio sem fim, que pede mais quando a fila
//! está acabando. A lógica está em `crate::radio`.

use super::Player;
use super::menu::AoChegar;
use crate::radio::{lista_inicial, novas, precisa_de_mais};
use crate::remoto::{PaginaRemota, PedidoDePagina};
use provedores::{Faixa, Item};
use std::time::{Duration, Instant};

/// Quanto o rádio espera mais músicas antes de desistir desta vez.
const ESPERA_DO_RADIO: Duration = Duration::from_secs(25);
/// Depois de uma falha, quanto espera para pedir de novo.
const DEPOIS_DA_FALHA: Duration = Duration::from_secs(30);

impl Player {
    /// Toca o rádio de uma faixa (ela primeiro) ou de um artista: as parecidas chegam e tocam.
    pub(crate) fn tocar_radio(&mut self, item: &Item) {
        let Some(pedido) = crate::paginas::pedido_do_radio(item) else { return };
        if self.avisar_se_nao_toca(item.servico()) {
            return;
        }
        match self.local.remoto.pagina(&pedido).as_deref() {
            Some(PaginaRemota::Erro(_)) => self.local.remoto.de_novo(&pedido),
            _ => self.local.remoto.abrir_pagina(pedido.clone()),
        }
        self.radio.desligar();
        self.radio.semente = item.faixa().cloned();
        self.tocar_ao_chegar = Some((pedido, Instant::now(), AoChegar::Radio));
        self.avisar(format!("Montando o rádio de \"{}\"...", crate::paginas::cartao(item).titulo));
    }

    /// As parecidas chegaram: toca a semente e elas, e liga o rádio sem fim.
    pub(super) fn comecar_radio(&mut self, parecidas: &[Faixa]) {
        let semente = self.radio.semente.take();
        let lista = lista_inicial(semente.as_ref(), parecidas);
        self.tocar_faixas(&lista, 0);
        self.radio.ligar(&lista);
    }

    /// A cada quadro: com o rádio ligado e a fila acabando, pede o rádio da última faixa e acrescenta as novas. A fila
    /// trocada por outra coisa (a última não é do rádio) desliga o rádio.
    pub(super) fn seguir_o_radio(&mut self) {
        if !self.radio.ligado {
            return;
        }
        let agora = Instant::now();
        let ultima = self.local.fila.itens().last().and_then(|m| m.remota.clone());
        let Some(ultima) = ultima.filter(|r| self.radio.vistos.contains(&format!("{}:{}", r.servico, r.id))) else {
            self.radio.desligar();
            return;
        };
        if let Some((de, desde)) = self.radio.pedido.clone() {
            let pedido = PedidoDePagina::RadioDaFaixa { servico: de.servico.clone(), id: de.id.clone() };
            match self.local.remoto.pagina(&pedido).as_deref() {
                Some(PaginaRemota::Itens(itens, _)) => {
                    self.radio.pedido = None;
                    let (parecidas, _) = crate::paginas::faixas_e_albuns(itens);
                    let vieram = novas(&parecidas, &mut self.radio.vistos);
                    if vieram.is_empty() {
                        // Tudo repetido: tenta de novo daqui a pouco (a última pode mudar).
                        self.radio.espera_ate = Some(agora + DEPOIS_DA_FALHA);
                    } else {
                        let musicas: Vec<_> = vieram
                            .iter()
                            .map(|f| crate::remoto::musica_de(f, &self.nome_do_servico(&f.servico)))
                            .collect();
                        log::info!("rádio: mais {} músicas", musicas.len());
                        self.local.adicionar_a_fila(musicas);
                    }
                }
                Some(PaginaRemota::Erro(motivo)) => {
                    log::info!("rádio: não vieram mais músicas ({motivo})");
                    self.radio.pedido = None;
                    self.radio.espera_ate = Some(agora + DEPOIS_DA_FALHA);
                }
                _ if agora.duration_since(desde) > ESPERA_DO_RADIO => {
                    self.radio.pedido = None;
                    self.radio.espera_ate = Some(agora + DEPOIS_DA_FALHA);
                }
                _ => {}
            }
            return;
        }
        let pode = self.radio.espera_ate.is_none_or(|t| agora >= t);
        if pode && precisa_de_mais(self.local.fila.itens().len(), self.local.fila.atual()) {
            let de = Faixa { servico: ultima.servico.clone(), id: ultima.id.clone(), ..Faixa::default() };
            let pedido = PedidoDePagina::RadioDaFaixa { servico: ultima.servico, id: ultima.id };
            match self.local.remoto.pagina(&pedido).as_deref() {
                Some(PaginaRemota::Erro(_)) => self.local.remoto.de_novo(&pedido),
                _ => self.local.remoto.abrir_pagina(pedido),
            }
            self.radio.pedido = Some((de, agora));
        }
    }
}
