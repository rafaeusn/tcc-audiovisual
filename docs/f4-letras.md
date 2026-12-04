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

## Fase 4 do plano v3, parte 2: estilos e a bolinha (02/12/2026)

Plano em [`superpowers/plans/2026-12-02-fase4-parte2-estilos-e-bolinha.md`](superpowers/plans/2026-12-02-fase4-parte2-estilos-e-bolinha.md).

| Parte | Onde |
| --- | --- |
| Os ajustes: `letra-estilo` (`EstiloDaLetra`: destaque, brilho, foco, simples, cartaz, calma), `letra-tamanho` (60 a 180, de 10 em 10), `letra-bolinha` | `nucleo::ajustes` |
| A aparência de cada estilo: família, peso, escala, quanto encolhe e apaga por linha, o brilho | `player/src/letra_estilo.rs` (`aparencia`, `Aparencia::alfa`, `tamanho`) |
| A bolinha: esperar, pular num arco, achatar, o anel, pular para a linha seguinte nas pausas (0,25 s no mínimo), parada com movimento reduzido | `player/src/bolinha.rs` (`posicao`) |
| Rolar para ler para trás e voltar depois de 4 s | `player/src/rolagem_da_letra.rs` |
| O desenho: as linhas no estilo, a luz do Brilho (sombra desfocada atrás da linha), e a bolinha num `canvas` que mede as palavras com `shape_text` e `position_for_index` (com a quebra de linha) | `ui/letra_cheia.rs` (`linhas_da_letra_cheia`, `desenho_da_bolinha`) |
| As Configurações: as fichas dos estilos, o tamanho, a bolinha e a prévia (três linhas inventadas num laço de 6 s) | `ui/configuracoes.rs` (`previa_da_letra`, `linhas_de_exemplo`) |

- Sem fonte nova: o Cartaz usa a Instrument Sans Titulo, que o app já tinha; o GPUI 0.2 não desfoca texto, então a distância
  vira opacidade e tamanho.
- Conferido numa cópia muda: a prévia com a bolinha andando (Destaque e Cartaz) e a tela cheia com uma letra palavra por
  palavra da Better Lyrics no Cartaz, a bolinha passando de uma palavra à outra em fotos seguidas.
- Não conferido: os outros quatro estilos na tela cheia, 60% e 180%, a rodinha, o pulo entre linhas visto na tela e a Ilha
  (que continua com a letra dela, sem estilo nem bolinha). Os movimentos mais elaborados entre linhas (bumerangue, laço,
  mergulho, ricochete) ficaram para depois.

## Fase 4 do plano v3, parte 3: o cartão para compartilhar (04/12/2026)

Plano em [`superpowers/plans/2026-12-02-fase4-parte3-cartao.md`](superpowers/plans/2026-12-02-fase4-parte3-cartao.md).

| Parte | Onde |
| --- | --- |
| O cartão como SVG, desenhado pelo `resvg` sem janela: quadrado ou story, as linhas quebradas pela largura (palavra sem espaço partida por letra), de 64 px até 20 px para caber, a capa, o título, o artista e o crédito; o fundo na cor média da capa escurecida até o texto ler com 4,5:1 (cinza escuro sem capa); as fontes do app (a Instrument Sans negrito mede o texto, achada pelo nome e pelo peso) e as do Windows de reserva | crate `cartao` (`desenhar`, `cores`, `quebrar`, `Fontes::novas`); amostra: `cargo run -p cartao --example amostra -- <pasta>` |
| A escolha (até 12, na ordem da letra, sem as vazias), o nome do arquivo e a capa do Windows (BGRA) em RGBA e quadrada | `player/src/cartao_da_letra.rs` (`Escolha`, `nome_do_arquivo`, `capa_do_cartao`, `AcaoDoCartao`) |
| Abrir o modo (com a linha cantada marcada e a letra presa), sair dele (Esc, Pronto, fechar a tela cheia, outra música), copiar e salvar; o desenho numa thread, com as fontes carregadas uma vez | `app/letra.rs` (`compartilhar_letra`, `sair_do_cartao`, `fazer_cartao`, `salvar_cartao`), `Rolagem::prender` |
| As linhas como botões (fundo claro e ✓ nas marcadas, todas do mesmo tamanho, as cortadas na borda esmaecidas) e o rodapé (quantas, Quadrado e Story, Copiar, Salvar, Pronto; só ícones em janela estreita) | `ui/letra_cheia.rs` (`Escolhendo`, `rodape_do_cartao`) |

- Para testar sem a janela de salvar do Windows: `TCCPLAYER_CARTAO_EM=<pasta>` faz "Salvar imagem" gravar direto nela.
- Conferido numa cópia muda, com uma música inventada (um WAV com título, artista e capa) e uma letra inventada posta no banco
  de teste: entrar pelo módulo e pelo topo da tela cheia, marcar quatro linhas (uma longa, uma em japonês), trocar o formato,
  salvar o quadrado e o story (as imagens conferidas: a capa, a cor, a quebra, o japonês, o crédito), Esc e fechar a tela cheia
  saindo do modo, e o rodapé só de ícones em 700 × 560.
- Não conferido: "Copiar imagem" colando de verdade em outro app (a área de transferência do Rafael não foi tocada), a janela
  de salvar do Windows, uma música sem capa na tela (só o teste do crate) e o modo saindo ao trocar de música.

## Fase 4 do plano v3, parte 4: o editor de sincronia e o envio ao LRCLIB (04/12/2026)

Plano em [`superpowers/plans/2026-12-04-fase4-parte4-editor.md`](superpowers/plans/2026-12-04-fase4-parte4-editor.md). O envio
segue o que o LRCGET (MIT) faz: pedir um desafio, achar o número que o resolve (prova de trabalho com SHA-256) e mandar a letra
com o token.

| Parte | Onde |
| --- | --- |
| Escrever o LRC (por linha ou com o tempo de cada palavra) e o texto simples | `letras::escrever_lrc`, `texto_simples` (`lrc.rs`) |
| O envio: `Publicacao` (o corpo em camelCase, a duração arredondada), o desafio (`resolver_desafio`: SHA-256 de prefixo + número menor ou igual ao alvo, byte a byte) e `Cliente::publicar` (`request-challenge`, depois `publish` com `X-Publish-Token`; 201 é certo) | `letras::lrclib` |
| A edição guardada por música | `historico`: `letras_editadas`, `letra_editada`, `guardar_letra_editada` |
| O editor, só lógica e testado: linhas com o tempo e o de cada palavra, cursor e tecla morta, quebrar e juntar linhas, colar, marcar (com o atraso do toque), desfazer, acertar, o laço da linha e o resultado com os erros ("Falta o tempo da linha 3", "A linha 5 começa antes da 4") | `player/src/editor_da_letra.rs` (`Editor`) |
| A fonte "Sua edição" na thread das letras (vence a cadeia, zera o acerto) e no menu da fonte, com "Editar letra" | `letrista.rs` (`EDICAO`, `Recado::GuardarEdicao`, `UsarEdicao`), `menu.rs` (`Acao::UsarEdicao`, `EditarLetra`) |
| Abrir, guardar, descartar (segundo Esc em 3 s), o laço do Ritmo, as teclas, o envio numa thread | `app/editar_letra.rs` |
| A tela (por cima da letra em tela cheia: topo, Texto/Ritmo, a lista das linhas com o tempo, a confirmação do envio) e o texto do sistema indo à linha atual | `ui/editor_da_letra.rs`, `ui/campo.rs` |

- Conferido numa cópia muda, com a música e a letra inventadas da parte 3: abrir pelo lápis, escrever com acento, quebrar e
  juntar linhas, descer 20 linhas (a lista acompanha), o Ritmo (entrou 1 s antes da linha, duas marcas gravadas, o laço voltando
  de 15,11 s a 8,50 s no registro), Guardar ("Letra guardada", o rodapé "Letra: Sua edição", o acerto em 0), o menu com "Sua
  edição" marcada e "Editar letra", a confirmação do envio (32 linhas, com os tempos) e Cancelar nela, uma música sem álbum nem
  letra (o editor vazio, duas linhas escritas, Enviar apagado com "Falta o álbum desta música") e a música trocando no meio
  ("A edição foi descartada: a música mudou"). Achado e consertado na conferência: a lista não rolava até a linha atual.
- Não conferido: **o envio de verdade ao LRCLIB** (fica para quando o Rafael quiser, com uma música dele; o desafio e o corpo
  têm testes), "Colar a letra" (a área de transferência do Rafael não foi tocada), o modo por palavra marcado na tela, o atraso
  do toque, ← → no Ritmo e um IME de verdade.
- Consertado no mesmo dia (da parte 2): na tela cheia, uma linha longa demais para duas linhas no tamanho da cantada era
  cortada no meio da palavra. Agora ela encolhe até caber (até 45% do tamanho; `escala_que_cabe` em `ui/letra_cheia.rs`),
  também no modo de escolher as linhas do cartão. Conferido na cópia com a letra inventada, em 100% e 180%.
