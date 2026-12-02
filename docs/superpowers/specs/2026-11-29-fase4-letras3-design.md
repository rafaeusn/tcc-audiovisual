# Fase 4 do plano v3: Letras 3

Desenho de 29/11/2026, a partir do [plano v3](../../plano-v3.md) (fase 4 e as sobras da seção 3.1), do que a F4 deixou
([f4-letras.md](../../f4-letras.md)) e de como MixMusic, limusic, Spotifast e o núcleo do SimpMusic fazem (lidos nas cópias
locais em 29/11).

## Por que

As letras são uma das partes mais vistas do app, e a F4 deixou quatro buracos: músicas sem letra porque nenhuma das três fontes
de hoje tem (versões ao vivo, música asiática, o que só o Spotify tem), a tela cheia com um estilo só, nada para compartilhar e
nenhum jeito de consertar uma letra fora de hora. O Rafael quer a fase inteira, e que a letra corrigida possa ser enviada à base
comunitária (LRCLIB), para todo mundo.

## Metas

1. Mais fontes, na cadeia que já existe, e um jeito de escolher outra quando a escolhida veio errada.
2. A tela cheia com estilos e a bolinha que pula de palavra em palavra.
3. Um cartão de imagem com um trecho da letra, para compartilhar.
4. Um editor para corrigir o texto e os tempos, guardado por música, com o envio opcional ao LRCLIB.

## Fora (não-metas)

- A letra desenhada dentro do visual (fase 6).
- Mudar a velocidade da música no editor (o tocador não tem velocidade; o editor repete a linha na velocidade normal).
- Leitura japonesa do kanji (kagome e o dicionário de 11 MB): fica para depois.
- Letras de vídeos alinhadas ao clipe pelo áudio (o "Time lyrics to music videos" do MixMusic): fica para depois.

## Anti-metas (o que faria a fase falhar mesmo funcionando)

- A letra demorar mais para aparecer do que hoje: as fontes novas não podem atrasar a primeira letra sincronizada.
- Mandar algo da pessoa para fora sem ela pedir: o envio ao LRCLIB é sempre por um botão, com confirmação.
- Reproduzir letras no chat ou nos documentos (regra 5): os testes usam letras inventadas.

## Regras que valem

- Regras 1 e 2 do AGENTS.md: todas as fontes, oficiais ou não; nada de quebrar DRM.
- O agente HTTP genérico das letras (`Player-Escuta/<versão>`); nada da pessoa vai junto, fora o que o pedido precisa
  (título, artista, álbum, duração, ids da faixa).
- O crédito da fonte aparece onde a letra aparece, e no cartão (as licenças da Unison e da AMLL pedem).
- Medidas pelo `ui/medidas.rs`; texto com "…" por `ui::linha`; testes da lógica nova; o Player do Rafael não é fechado; a
  release atualizada no fim de cada parte.

## Como é hoje

- `crates/letras`: `Fonte { BetterLyrics, Unison, Lrclib }`, `em_cadeia` (a primeira sincronizada vence; com "preferir palavra
  por palavra", segue até uma com nota 3), LRC com palavras, TTML, tradução e romanização.
- `player/src/letrista.rs`: a thread das letras, que guarda a letra com a fonte, o acerto e a tradução no `historico`.
- `ajustes.letra_fontes` e `letra_fontes_desligadas` (a ordem e o liga/desliga, em Configurações › Letras).
- `ui/letra_cheia.rs`: a tela cheia (Y), um estilo, sem bolinha.
- O protocolo dos provedores tem a capacidade `Letra`, sem pedido nenhum.
- O `rustypipe` 0.11 tem `music_lyrics` (a letra em texto do YouTube Music) e as legendas no `player`.

## As abordagens

**Fontes que precisam da sessão de um serviço (Spotify, YouTube Music, legendas).**
- (a) **Pelo provedor, com um pedido novo `letra` no protocolo** (escolhida). O provedor já tem a sessão (o Spotify, o
  token do Login5; o YouTube Music, o `rustypipe`), e a thread das letras pergunta ao provedor da faixa, como já pergunta às
  fontes da internet. O Spotifast faz o pedido `color-lyrics` com a sessão do librespot, como o nosso provedor faria.
- (b) Repetir o login dentro do crate `letras`: duplicaria a sessão e os segredos; descartada.

**As fontes sem sessão (NetEase, QQ, KuGou, Genius, AMLL).** Direto no crate `letras`, como as três de hoje (o limusic faz
assim). Não há segunda opção razoável.

**O cartão.**
- (a) **Desenhar fora da tela, numa imagem** (escolhida): `tiny-skia` para o fundo, a capa e as formas, e um rasterizador de
  fonte com as nossas fontes embutidas (o MixMusic faz igual, com `image/draw`). Sai igual em qualquer PC e não depende da janela.
- (b) Fotografar uma área da janela: depende do tamanho da janela, do tema e do que está por cima; descartada.

**O editor.** Um modo da página Letra, sobre a música que o Player toca (o MixMusic edita o texto com os tempos; o limusic
tem o modo de bater no ritmo). Juntos, porque um conserta o que o outro não pega.

## O desenho, em 4 partes

Cada parte é entregue, testada, conferida numa cópia e posta na release antes da seguinte.

### Parte 1: fontes novas e escolher a fonte

**Protocolo** (`crates/provedores`): pedido `letra { faixa }` (capacidade `Letra`), resposta `letra` com `{ formato: "lrc" |
"ttml" | "texto", conteudo, idioma?, legendas? }`. `legendas` lista as faixas de legenda do vídeo (idioma, se é automática),
para o menu escolher. Um provedor antigo responde erro e a cadeia segue.

- **Spotify**: `spclient` `/color-lyrics/v2/track/<id>` com a sessão (como o Spotifast, `player.rs`), as linhas com
  `startTimeMs` e, quando vêm, as sílabas; vira LRC (com palavras). Sem letra, ou sem sessão, responde "não tem".
- **YouTube Music**: a letra em texto (`music_lyrics`, pelo id da página de letra da faixa) e as legendas do vídeo (as escritas
  por gente; as automáticas ficam de fora), convertidas em LRC por linha. Para uma faixa de outro serviço, as legendas da
  gravação casada pelo Match só valem com a mesma duração (±3 s), como o MixMusic.

**No crate `letras`**, fontes novas (`Fonte` ganha as variantes, na ordem padrão abaixo):
- **NetEase** (`music.163.com/api/search/get` e `/api/song/lyric`, com o `Referer` do site), **QQ** (`smartbox_new` e
  `fcg_query_lyric_new`) e **KuGou**, como o limusic (`lyrics.rs`): busca pelo título e artista, o candidato pela duração (o
  limusic mostra que a primeira resposta muitas vezes é outra versão), LRC por linha.
- **AMLL TTML DB**: o TTML palavra por palavra pelo id da faixa no Spotify (`spotify-lyrics/<id>.ttml`) ou no NetEase
  (`ncm-lyrics/<id>.ttml`, com o id que a busca do NetEase achou), no endereço `raw.githubusercontent.com/amll-dev/amll-ttml-db/
  refs/heads/main/...`. O crédito diz "AMLL TTML DB".
- **Genius**: o texto (sem tempos) e os **significados** de cada trecho (as anotações). O texto só entra na cadeia como as
  outras de texto puro (sincronizada ganha); os significados aparecem à parte (abaixo).

**Quem pergunta a quem** (decisão do Claude): as fontes do provedor só valem para faixas que ele conhece. Spotify: faixas do
Spotify. YouTube Music e legendas: faixas do YouTube Music e as de outro serviço (ou do Modo Escuta) que o Match casou com uma
gravação de lá (`pares`). Uma música do computador ou sem par pula essas três.

**A cadeia** (`em_cadeia`) ganha as fontes do provedor (`Spotify`, `YouTube Music`, `Legendas do YouTube`) ao lado das da
internet. Ordem padrão: Better Lyrics, Unison, Spotify, AMLL, LRCLIB, NetEase, QQ, KuGou, YouTube Music, Legendas do YouTube,
Genius. A regra da F4 continua (sincronizada ganha de texto; "preferir palavra por palavra" pergunta a mais); de duas de texto
puro, a mais longa. Uma fonte pela rede tem 3 s no máximo antes de a cadeia seguir (o MixMusic faz igual), e um 429 deixa a
fonte de lado pelo tempo que ela pediu (até 1 h). Os ajustes `letra_fontes` aceitam as novas (as conhecidas entram no fim, como
hoje).

**Escolher outra fonte**: no módulo Letra, na página Letra da faixa e na tela cheia, o rótulo da fonte abre um menu com todas as
fontes ligadas e o que cada uma respondeu ("Mostrando", "Achou: palavra por palavra, 42 linhas", "Não achou", "Fora do ar",
"Ainda não perguntada"). Escolher uma que achou mostra na hora; uma não perguntada é perguntada então. A escolha fica guardada
por música (no `historico`) e "Automático" volta à cadeia. Com legendas, cada idioma escrito por gente vira uma entrada.

**Significados (Genius)**: na página Letra da faixa, um botão "Significados" mostra, ao lado ou embaixo de cada trecho anotado,
o texto da anotação (sem HTML). Só aparece quando o Genius achou a música.

### Parte 2: estilos e a bolinha na tela cheia

**Estilos** (`ajustes.letra_estilo`, Configurações › Letras › Estilo da tela cheia, com uma prévia pequena que anda), seis, como
o MixMusic, adaptados ao que o GPUI 0.2 sabe (ele não desfoca texto: a distância vira opacidade e tamanho):

| Estilo | Letra | As outras linhas |
| --- | --- | --- |
| Destaque (padrão) | Muito grande, negrito | Apagam rápido com a distância |
| Brilho | Arredondada, negrito; a palavra cantada com um halo (sombra de cor) | Apagam |
| Foco | Negrito, regular | Apagam e diminuem com a distância |
| Simples | A do app | Só apagam um pouco |
| Cartaz | Pesada e estreita, grande | Apagam |
| Calma | Pequena, média | Quase não apagam |

As fontes que faltam (uma arredondada e uma estreita e pesada, ambas OFL) entram em `recursos/fontes` com a licença. Também:
`ajustes.letra_tamanho` (60% a 180%, de 10 em 10).

**A bolinha** (`ajustes.letra_bolinha`, ligada): só em letra palavra por palavra. Espera na palavra até os últimos instantes
antes da próxima, pula num arco e pousa quando ela começa, com achatamento e um anel que se espalha; encosta no topo das letras
da palavra. Entre linhas, vai da última palavra à primeira da próxima, se a pausa der tempo (senão espera a próxima linha). Com
"movimento reduzido" do Windows (já lido pelo app), ela fica parada na palavra cantada. Desenhada num `canvas` por cima da
letra; a conta (onde está, altura, achatamento) é pura e testada (`letra_bolinha.rs`). Os movimentos entre linhas do MixMusic
(bumerangue, laço, mergulho, ricochete) ficam para depois: entra o pulo.

A tela cheia ganha também: a letra desliza até a linha cantada (mola, como já faz o módulo), e rolar com a rodinha deixa ler
para trás por alguns segundos antes de voltar a seguir.

### Parte 3: o cartão para compartilhar

- **Escolher as linhas**: "Compartilhar" no menu da letra (módulo, página Letra, tela cheia) entra no modo de escolher; cada
  clique numa linha a marca ou desmarca (até 12); clicar não pula a música nesse modo; Esc ou "Pronto" sai.
- **O cartão** (`crates/cartao`, puro e testado, sem janela): quadrado (1080 × 1080) ou story (1080 × 1920). As linhas grandes;
  embaixo a capa, o título e o artista; no fim, a fonte da letra ("Letra: Unison, enviada por <nome>" quando a Unison diz quem
  enviou). A marca do app entra quando o logo do Resona estiver escolhido (decisão do Claude: até lá, o cartão sai sem marca). Cores tiradas da capa (a cor dominante escurecida, com o contraste do texto conferido em
  4,5:1). A linha sai como está na tela (traduzida ou em letras latinas, se a pessoa estava vendo assim). Letras de outra
  escrita (japonês, coreano, chinês) usam uma fonte do Windows de reserva quando as nossas não têm a letra.
- **Saída**: "Copiar imagem" põe o PNG na área de transferência (para colar no WhatsApp, Discord) e "Salvar imagem" abre a
  janela de salvar do Windows (a pasta Imagens por padrão).

### Parte 4: o editor de sincronia e o envio ao LRCLIB

Na página Letra da faixa, "Editar letra" (também no menu da fonte). Só para a música que o Player toca (local ou de serviço);
no Modo Escuta de outro app, o botão explica que precisa tocar pelo Player.

- **Editar o texto**: a letra como LRC (`[01:02.50]` antes da linha, `<01:02.50>` antes da palavra), num campo de várias
  linhas (`ui/campo.rs` ganha o modo de várias linhas). Sem tempos vira letra de texto.
- **Bater no ritmo**: uma linha por vez, em laço (pula para 1 s antes do começo da linha e repete); espaço marca a próxima
  palavra (ou a linha inteira, em letra por linha); Enter aceita a linha e vai à próxima; Backspace desfaz a última marca;
  ← e → mexem a linha inteira em 0,05 s (Shift, 0,5 s). Um ajuste de "atraso do toque" (o tempo de reação, medido nas primeiras
  marcas ou posto à mão) é descontado. A lógica (o laço, as marcas, desfazer, montar o LRC) é pura e testada.
- **Guardar**: a letra editada fica no `historico` como a fonte "Sua edição" da música, e ganha de todas as outras até a pessoa
  escolher outra fonte ou "Automático". O acerto de sincronia da F4 continua por cima.
- **Enviar ao LRCLIB**: o botão "Enviar ao LRCLIB" (só com título, artista, álbum e duração conhecidos) mostra o que vai ser
  enviado e pede confirmação; então pede o desafio (`POST /api/request-challenge`, `{prefix, target}`), resolve a prova de
  trabalho (como o solucionador do LRCGET, `challenge_solver.rs`, a conferir na implementação) numa thread, e manda
  `POST /api/publish` com `X-Publish-Token: <prefix>:<nonce>` e `{trackName, artistName, albumName, duration, plainLyrics,
  syncedLyrics}`. O `syncedLyrics` vai por linha (os tempos de cada palavra saem, decisão do Claude: é o formato que o LRCLIB
  documenta), e o `plainLyrics` é o texto sem tempos. 201 é sucesso ("Enviada ao LRCLIB"); um erro diz o motivo. Nada é enviado sem o clique e a confirmação.

## O que fica para quem constrói

- Os nomes de tipos e funções, a divisão em arquivos e o formato exato das tabelas novas no `historico`.
- O rasterizador de fonte do cartão (`ab_glyph`, `fontdue` ou `cosmic-text`), desde que a licença passe no `cargo deny`.
- Quais fontes OFL entram para os estilos.
- Os textos de cada estado, seguindo o tom do app (frases curtas, sem caixa alta).

## Como conferir

- Testes de unidade: cada conversão de fonte (com respostas inventadas, nunca letra de verdade nos arquivos de teste), a cadeia
  com as fontes novas, o menu de fontes, a bolinha, o cartão (tamanho, cores, contraste, corte de linha), o editor e a prova de
  trabalho.
- Ao vivo, pelo exemplo `buscar_letra` (já existe), com músicas de cada fonte.
- Numa cópia muda, por `PrintWindow`: o menu de fontes, cada estilo, a bolinha (fotos em instantes seguidos), o cartão salvo e o
  editor. O envio ao LRCLIB é conferido até a tela de confirmação; enviar de verdade só com o Rafael pedindo, numa música dele.
