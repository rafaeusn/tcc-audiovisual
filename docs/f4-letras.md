# F4: Letras 2.0

Feita em 22/11/2026. Plano em [`plano-v2.md`](plano-v2.md), fase F4.

## O que entrou

| Parte | Onde |
| --- | --- |
| Fontes em cadeia: Better Lyrics, Unison e LRCLIB, na ordem dos ajustes | `crates/letras/src/fontes.rs` (`Fonte`, `Achada`, `em_cadeia`) |
| TTML (Better Lyrics, Unison) convertido em LRC com o tempo de cada palavra; vocais de fundo entre parênteses | `crates/letras/src/ttml.rs` |
| Tradução pela Unison, até 200 linhas por pedido | `crates/letras/src/traducao.rs` (`Cliente::traduzir`) |
| Letras latinas feitas no computador (`any_ascii`) | `crates/letras/src/traducao.rs` (`romanizar`) |
| A letra guardada com a fonte; acerto de sincronia e traduções guardados | `crates/historico` (colunas e tabelas `letras.fonte`, `atrasos_de_letra`, `traducoes_de_letra`) |
| A thread das letras: cadeia, acerto, tradução | `player/src/letrista.rs` |
| Configurações › Letras | `player/src/ui/configuracoes.rs` (`bloco_letras`) e os ajustes `letra-*` |
| Texto embaixo de cada linha (módulo, Ilha, tela cheia) | `Player::extra_da_linha`, `ui/painel/letra.rs`, `ui/ilha/conteudo.rs` |
| Letra em tela cheia (Y) | `player/src/ui/letra_cheia.rs` |

## Como a cadeia decide

- Cada fonte devolve uma `Achada` com nota: 3 palavra por palavra, 2 por linha ou instrumental, 1 só o texto, 0 nada.
- A primeira com a letra sincronizada vence. Com "Preferir palavra por palavra", a cadeia continua até achar uma
  com nota 3 e, se não achar, fica com a melhor que viu.
- Uma fonte que falha pela rede é pulada. Só quando todas falham a busca volta como "sem conexão" (e tenta de novo).
- Uma letra guardada antes da F4 (sem fonte, só do LRCLIB, sem palavras) aparece na hora e a cadeia roda uma vez; a
  nova só entra se for melhor.

## Os serviços

- **Better Lyrics**: `GET api.betterlyrics.org/getLyrics?s=&a=&al=&d=`, devolve `{ttml}`. 401, 404 e 422 querem dizer
  "não tem". Precisa do álbum e da duração para acertar.
- **Unison**: `GET unison.betterlyrics.org/lyrics?v=<id do vídeo>` ou por `song`, `artist`, `album` e `duration`.
  `POST /translate` com `{lines, to, videoId?}` traduz pelo Google e devolve a tradução e se a linha precisava.
- **LRCLIB**: como antes.
- O agente é genérico (`Player-Escuta/<versão>`); nada da pessoa vai junto. O manifesto do módulo Letra (versão 2)
  declara os três endereços, e quem já tinha o módulo aceita de novo na Loja.

## Testado

- Testes de unidade: TTML (palavras, vocais de fundo, entidades, tradução e romanização embutidas ignoradas), a nota
  e a regra da cadeia, letras latinas (cirílico, grego, kana, hangul, hanzi, latino com acento), os ajustes e o banco
  (acerto e tradução por idioma).
- Ao vivo, pelo exemplo `cargo run -p letras --example buscar_letra -- "<título>" "<artista>" "<álbum>" <s>`: a Better
  Lyrics devolveu uma faixa palavra por palavra e a tradução voltou para quase todas as linhas.
- Na cópia de teste: a faixa do YouTube Music com a letra palavra por palavra da Better Lyrics, a tradução no módulo e
  na tela cheia, o acerto guardado e a seção Letras.

## Ficou para depois

- Estilos da tela cheia e a bolinha nas pausas.
- O cartão para compartilhar um trecho.
- A letra desenhada no visual.
- Leitura japonesa do kanji (hoje vira a leitura chinesa).

## Fase 4 do plano v3, parte 1: fontes novas (02/12/2026)

Desenho em [`superpowers/specs/2026-11-29-fase4-letras3-design.md`](superpowers/specs/2026-11-29-fase4-letras3-design.md),
plano em [`superpowers/plans/2026-11-30-fase4-parte1-fontes.md`](superpowers/plans/2026-11-30-fase4-parte1-fontes.md).

| Fonte | Como | Onde |
| --- | --- | --- |
| Spotify | `spclient` `/color-lyrics/v2/track/<id>/image/spotify:image:<capa>` com a sessão, como o Spotifast; `LINE_SYNCED` vira LRC (as sílabas viram `<mm:ss.cc>`) | `provedores/spotify` (`PelaSessao::letra`, `conversao::letra_do_spotify`) |
| YouTube Music | `music_details` → `lyrics_id` → `music_lyrics` (texto) | `provedores/youtube-music` (`YoutubeMusic::letra`) |
| Legendas do YouTube | `player` → as legendas que não são automáticas, lidas em `json3` e viradas LRC por linha; a resposta lista os idiomas | `provedores/youtube-music` (`conversao::lrc_das_legendas`) |
| AMLL TTML DB | `raw.githubusercontent.com/amll-dev/amll-ttml-db/refs/heads/main/spotify-lyrics/<id>.ttml`, senão `ncm-lyrics/<id do NetEase>.ttml` | `letras::fontes` (`Cliente::amll`) |
| NetEase | `POST music.163.com/api/search/get`, `GET /api/song/lyric`; tenta até 3 versões, da duração mais perto | `letras::asiaticas` |
| QQ Música | `smartbox_new.fcg`, `fcg_play_single_song.fcg` (a duração), `fcg_query_lyric_new.fcg` | `letras::asiaticas` |
| KuGou | `mobilecdn.kugou.com/api/v3/search/song` (a busca do site, que o limusic usa, respondia vazio), `krcs.kugou.com/search`, `lyrics.kugou.com/download` (base64) | `letras::asiaticas` |
| Genius | `genius.com/api/search/song`; o texto pelo `embed.js` (a página responde 403 a programas); os significados por `/api/referents` | `letras::genius` |

- O protocolo ganhou o pedido `letra { faixa, legendas, idioma }` e a resposta `letra { formato, conteudo, idioma,
  legendas }` (`ok` = não tem). O Player monta uma pergunta por fonte do provedor (`Remoto::pergunta_de_letra`, 3 s) e
  a thread das letras a chama dentro da cadeia (`letrista::cadeia_com`). As fontes do provedor só valem para as faixas
  que o Player toca: o Spotify nas faixas de lá; o YouTube Music e as legendas nas de lá ou com par de lá pelo Match
  (`app::letra::fontes_do_provedor`).
- A cadeia anota o que cada fonte respondeu (`letras::Cadeia`, `Respondeu`), e a resposta da thread leva o estado de
  cada fonte ligada (`letrista::EstadoDaFonte`). O menu "Escolher outra fonte" (`menu::Alvo::FonteDaLetra`) abre pelo
  rodapé da letra no módulo (e na aba Letra da faixa) e na tela cheia. A escolha fica no `historico`
  (`escolhas_de_letra`); "Automático" a apaga e roda a cadeia de novo.
- Os significados: `Letrista::pedir_significados`, `significados::anotar` (em que linhas cada trecho está, sem
  maiúsculas nem acentos) e a lista embaixo da letra na página da faixa.
- Conferido ao vivo, sem mostrar letra: NetEase e QQ com uma música chinesa (por linha); o YouTube Music (texto, 44
  linhas) e as legendas em inglês (38 linhas) pelo protocolo; o Spotify com a conta do teste da F6 (LRC por linha, 35
  linhas); a busca e as anotações do Genius pelo `curl`.
