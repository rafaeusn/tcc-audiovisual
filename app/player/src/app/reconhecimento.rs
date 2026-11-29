//! O reconhecimento pelo som no `Player`: o botão "o que está tocando?", o reconhecimento sozinho quando o app não diz o
//! que toca, e a música reconhecida no lugar do "tocando agora" vazio.

use super::Player;
use crate::reconhecedor::{Evento, SILENCIO_ESQUECE, faixa_reconhecida};
use sessao::Estado;
use std::time::{Duration, Instant};

/// Som sem parar por tanto tempo antes de reconhecer sozinho (o trecho inteiro tem que ser da música).
const SOM_PARA_RECONHECER: Duration = Duration::from_secs(reconhecer::SEGUNDOS as u64);

/// Reconhecer sozinho: ligado, a tela mostra outro app que não diz o que toca, o som segue há 12 s e a escuta ouve
/// esse app. Logo depois de a origem passar da música do Player para outro app, a escuta ainda pode estar ouvindo a do
/// Player: reconhecer ali daria a música do próprio Player como "Reconhecida pelo som".
fn pode_reconhecer_sozinho(
    ligado: bool,
    origem_local: bool,
    outro_diz_o_que_toca: bool,
    ouvindo_o_player: bool,
    som_ha: Option<Duration>,
) -> bool {
    ligado
        && !origem_local
        && !outro_diz_o_que_toca
        && !ouvindo_o_player
        && som_ha.is_some_and(|d| d >= SOM_PARA_RECONHECER)
}

impl Player {
    /// Reconhece os últimos 12 s de som. `por_toque`: a pessoa pediu (o resultado aparece num aviso).
    pub(super) fn reconhecer_agora(&mut self, por_toque: bool) {
        match self.escuta.trecho_para_reconhecer() {
            Some((som, fim)) => {
                if self.reconhecedor.pedir(som, fim, por_toque) && por_toque {
                    self.avisar("Ouvindo para reconhecer...");
                }
            }
            None if por_toque => self.avisar("Ainda juntando som: o reconhecimento precisa de 12 s de música."),
            None => {}
        }
    }

    /// A cada quadro: recolhe o que o Shazam respondeu, esquece a reconhecida no silêncio e reconhece sozinho quando o
    /// app não diz o que toca. Devolve se a música reconhecida mudou (a tela troca o "tocando agora").
    pub(super) fn seguir_reconhecimento(&mut self) -> bool {
        let agora = Instant::now();
        let antes = self.reconhecedor.reconhecida().map(|(r, _)| (r.titulo.clone(), r.artista.clone()));
        if self.retrato.gate > 0.5 {
            self.som_desde.get_or_insert(agora);
            self.silencio_desde = None;
        } else {
            self.som_desde = None;
            self.silencio_desde.get_or_insert(agora);
        }
        match self.reconhecedor.quadro(agora) {
            Some(Evento::Achou { titulo, artista, por_toque: true }) => {
                let de = if artista.is_empty() { String::new() } else { format!(", de {artista}") };
                self.avisar(format!("É {titulo}{de}."));
            }
            Some(Evento::NaoAchou { por_toque: true }) => self.avisar("Não reconheci esta música."),
            Some(Evento::Falhou { motivo, por_toque: true }) => {
                self.avisar(format!("Não deu para reconhecer: {motivo}."))
            }
            _ => {}
        }
        // Silêncio longo: a música acabou (ou parou); a próxima é outra.
        if self.silencio_desde.is_some_and(|d| agora.saturating_duration_since(d) > SILENCIO_ESQUECE) {
            self.reconhecedor.esquecer();
        }
        let sozinho = pode_reconhecer_sozinho(
            self.ajustes.reconhecer_sozinho,
            self.origem_local,
            self.outro.faixa.is_some(),
            self.escuta.ouvindo_o_player(),
            self.som_desde.map(|d| agora.saturating_duration_since(d)),
        ) && self.reconhecedor.hora_do_automatico(agora);
        if sozinho {
            self.reconhecer_agora(false);
        }
        let depois = self.reconhecedor.reconhecida().map(|(r, _)| (r.titulo.clone(), r.artista.clone()));
        antes != depois
    }

    /// O "tocando agora" dos outros apps, com a música reconhecida pelo som quando nenhum diz o que toca.
    pub(super) fn outro_na_tela(&self) -> Estado {
        match (&self.outro.faixa, self.reconhecedor.reconhecida()) {
            (None, Some((r, _))) => Estado {
                faixa: Some(faixa_reconhecida(r)),
                capa: self.reconhecedor.capa(),
                tocando: true,
                disponivel: self.outro.disponivel,
                ..Default::default()
            },
            _ => self.outro.clone(),
        }
    }

    /// O reconhecimento está a caminho (o topo mostra).
    pub(crate) fn reconhecendo(&self) -> bool {
        self.reconhecedor.reconhecendo()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_reconhece_sozinho_o_som_de_outro_app() {
        let doze = Some(SOM_PARA_RECONHECER);
        assert!(pode_reconhecer_sozinho(true, false, false, false, doze));
        assert!(!pode_reconhecer_sozinho(false, false, false, false, doze), "desligado");
        assert!(!pode_reconhecer_sozinho(true, true, false, false, doze), "a música do Player na tela");
        assert!(!pode_reconhecer_sozinho(true, false, true, false, doze), "o app já diz o que toca");
        assert!(!pode_reconhecer_sozinho(true, false, false, true, doze), "a escuta ainda ouve o Player");
        assert!(!pode_reconhecer_sozinho(true, false, false, false, Some(Duration::from_secs(5))), "pouco som");
        assert!(!pode_reconhecer_sozinho(true, false, false, false, None), "silêncio");
    }
}
