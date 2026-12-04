# Player (app em Rust)

Visualizador de música em tempo real. Ele funciona de dois jeitos: no **Modo Escuta**, analisa o som que o PC
está tocando (qualquer app) e move o visual; e como **player**, toca as músicas das pastas do computador.
Windows primeiro.

## Rodar

```powershell
cd app
cargo run -p player            # desenvolvimento
cargo run -p player --release  # como o usuário final vai usar
cargo test --workspace         # 165 testes (3 deles desenham os visuais na placa de vídeo)
cargo clippy --workspace --all-targets
```

Requisitos: Rust 1.88+, Windows 10/11 com DirectX 12. O `fxc.exe` do Windows SDK é usado pelo GPUI no build
(caminho em `.cargo/config.toml`).

Se o Windows bloquear o executável ou uma DLL do build ("Uma política de Controle de Aplicativo bloqueou este
arquivo", erro 4551), é o Controle Inteligente de Aplicativos avaliando um arquivo recém-compilado. Costuma passar
ao tentar de novo; para uma DLL de build, `cargo clean -p <pacote>` e compilar de novo.

## O que tem

| Parte | Onde | O que faz |
| --- | --- | --- |
| `nucleo` | `crates/nucleo` | Erros, pastas do usuário, ajustes (TOML, gravação atômica), comandos, registro em arquivo |
| `audio` | `crates/audio` | Captura do som do sistema (WASAPI loopback via `cpal`) ou de um app só (process loopback), num anel sem trava; volume do sistema |
| `analise` | `crates/analise` | FFT, descritores, ritmo (BPM, batida) e o diretor automático (port de `preview/*.js`) |
| `sessao` | `crates/sessao` | "Tocando agora" e controles de mídia do Windows (SMTC), com a capa |
| `historico` | `crates/historico` | O que foi ouvido, num SQLite local: execuções, estatísticas, as letras já buscadas (com a fonte), o acerto de sincronia de cada música e as traduções |
| `letras` | `crates/letras` | LRC (também com o tempo de cada palavra), TTML, as fontes em cadeia (Better Lyrics, Unison, AMLL, LRCLIB, NetEase, QQ, KuGou, Genius, com os significados; as do Spotify e do YouTube Music vêm pelos provedores), a tradução pela Unison e as letras latinas ([F4](../docs/f4-letras.md)) |
| `modulos` | `crates/modulos` | O formato dos módulos da Loja: manifesto, ações pedidas, aceite, lista de bloqueio, instalados |
| `tocador` | `crates/tocador` | Toca arquivos e endereços na internet (baixados aos pedaços, com pulo para qualquer ponto, uma vez só por faixa: o tocador e a pré-análise leem do mesmo download, e a faixa fica uns minutos na memória): decodifica (MP3, FLAC, WAV, OGG, M4A), mistura (sem intervalo, crossfade, ganho, equalizador, limitador) e entrega à saída de som por uma fila sem trava |
| `provedores` | `crates/provedores` | Os provedores de música (YouTube Music, Spotify... como programas à parte): formato comum das faixas, protocolo, casador entre serviços e o registro dos instalados. Ainda sem tela no app ([F1](../docs/f1-provedores.md)) |
| `preanalise` | `crates/preanalise` | Pré-análise das músicas do computador: o motor da análise roda sobre o arquivo inteiro (energia, trechos, drops, BPM) e mede a sonoridade (LUFS, ITU-R BS.1770); cache em `analises.db` |
| `biblioteca` | `crates/biblioteca` | As músicas do computador: varre as pastas, lê as etiquetas (com ReplayGain) e guarda num acervo SQLite com busca, álbuns, artistas e playlists |
| `servicos` | `crates/servicos` | Last.fm (autorização e scrobble), Discord (cartão "ouvindo"), a regra de quando a música conta e o cofre da conta |
| `integracao` | `crates/integracao` | O app dentro do Windows: botões na miniatura da barra de tarefas, ícone na bandeja, janela mini, a janela da Ilha |
| `visual` | `crates/visual` | Os três visuais em wgpu: Spectral (262 mil partículas), Fluxo e Barras, mais o modo seguro |
| `janela` | `crates/janela` | Camada do DirectComposition por baixo da interface, onde o visual é desenhado sem cópia |
| `player` | `player` | A interface em GPUI: arranjo responsivo, temas, skins, painel, dock, Loja, Biblioteca, barra de comandos |

Linhas de execução: `escuta` (captura + análise a 60 Hz), `sessao` (SMTC), `gravador` (salva os ajustes),
`historico` (soma o que toca e grava no banco), `letras` (busca a letra), `lastfm` e `discord` (os módulos de
serviço), `tocador` (decodifica e alimenta a saída de som), `biblioteca` (varre as pastas e responde às buscas)
e a da interface, que só lê o resultado
mais recente das outras e nunca espera por elas.

### Interface

- **Painel em módulos**: Ritmo (BPM em matriz de pontos), Energia, Estrutura da faixa (nível de agora e "desde
  quando"), Letra, Nesta sessão, Visual e Relógio. No **modo edição** (`E`) dá para arrastar um módulo sobre outro para
  trocar de lugar, tirar, adicionar e pôr o painel do outro lado. A ordem fica salva.
- **Letra** (módulo opcional, fora do painel por padrão): a linha de agora, a anterior e as próximas, rolando com
  a música numa mola (passa de leve e assenta). A linha de agora enche como num karaokê, letra por letra, com uma
  borda macia; quando o arquivo traz o tempo de cada palavra (o "LRC com palavras"), enche palavra por palavra no
  tempo dela. As outras linhas apagam e diminuem com a distância, e uma pausa vira "· · ·" enchendo até a próxima
  linha. A letra vem de onze fontes, perguntadas em ordem: Better Lyrics (muita letra palavra por palavra), Unison
  (a base aberta da Better Lyrics, que acha as faixas do YouTube Music pelo vídeo), a letra do próprio Spotify (nas
  faixas de lá, com a conta), a AMLL TTML DB (letras feitas à mão, sílaba por sílaba), [LRCLIB](https://lrclib.net),
  NetEase, QQ Música e KuGou (as melhores para música asiática), a letra em texto do YouTube Music, as legendas
  escritas por gente dos vídeos (versões ao vivo) e o Genius (só o texto). Cada uma espera no máximo 3 s, e uma que
  pede um tempo (429) fica de lado esse tempo. A primeira com a letra sincronizada vence; com "Preferir palavra por
  palavra", a cadeia continua até achar uma assim; de duas só de texto, a mais longa. O rodapé diz de onde veio a
  letra e, clicado, abre **Escolher outra fonte**: o que cada fonte respondeu ("mostrando", "por linha, 40 linhas",
  "não achou", "fora do ar", "ainda não perguntada"), cada idioma das legendas e "Automático". A escolha fica
  guardada para a música. A letra fica guardada no banco local; uma guardada antes da F4 (só do LRCLIB) é trocada
  uma vez se outra fonte tiver uma melhor.
  A busca usa o título, o artista, o álbum, a duração e (na faixa do YouTube Music) o id do vídeo, e só acontece
  enquanto o módulo está no painel, na Ilha ou na letra em tela cheia. Precisa que o app de origem informe a
  posição da música; os botões − e + acertam a sincronia em passos de meio segundo, e o acerto fica guardado
  para a música. Quando a busca não acha (ou acha a música errada), a lupa abre a busca manual: digita-se a
  música, escolhe-se um resultado e ele fica guardado como a letra daquela faixa.
- **Tradução e letras latinas** (Configurações › Letras): com "Traduzir a letra", cada linha ganha a tradução
  embaixo (português, inglês, espanhol, francês ou japonês), feita pela Unison e guardada por música e idioma.
  "Letras latinas" mostra embaixo a letra de outra escrita (coreano, japonês, chinês, cirílico, grego...) em
  letras latinas, feita no próprio computador. Vale no módulo, na Ilha e na tela cheia.
- **Letra em tela cheia** (`Y`, o botão de expandir no módulo Letra ou a barra de comandos): o visual ocupa a
  janela inteira, escurecido, e a letra rola grande por cima, a linha de agora enchendo palavra por palavra, com
  a tradução embaixo, a fonte e o acerto de sincronia no rodapé. O topo arrasta a janela; Esc fecha.
  **Estilos** (Configurações › Letras › Estilo da letra em tela cheia): Destaque (o padrão, muito grande), Brilho (uma luz
  clara atrás da linha cantada), Foco (as linhas apagam e diminuem com a distância), Simples (como o resto do app; as outras
  só apagam), Cartaz (a fonte condensada e pesada dos títulos) e Calma (pequena e quieta). **Tamanho da letra** de 60% a 180%; uma linha longa demais encolhe até caber em duas linhas.
  **Bolinha**: nas letras com o tempo de cada palavra, ela espera na palavra cantada, pula num arco e pousa quando a próxima
  começa, achatando e soltando um anel; nas pausas, pula para a primeira palavra da linha seguinte (se der tempo). Com os
  "Efeitos de animação" do Windows desligados ou o modo seguro, ela fica parada na palavra e a letra não desliza. Uma prévia
  nas Configurações mostra o estilo escolhido, com três linhas inventadas. A **rodinha** rola a letra para ler para trás; ela
  volta à linha cantada 4 s depois.
- **Compartilhar a letra** (o botão de compartilhar no rodapé do módulo Letra, no topo da letra em tela cheia, ou
  "Compartilhar" na aba Letra da página da faixa): a letra em tela cheia entra no modo de escolher, com a linha cantada já
  marcada. Clique nas linhas para marcar ou desmarcar (até 12); a letra fica parada (a rodinha ainda rola). No rodapé,
  Quadrado (1080 × 1080) ou Story (1080 × 1920), **Copiar imagem** (vai para a área de transferência, para colar numa
  conversa) e **Salvar imagem** (a janela de salvar do Windows, na pasta Imagens, com o nome "Artista - Título (letra).png").
  O cartão tem as linhas grandes (diminuem até caber), a capa, o título, o artista e o crédito da fonte da letra, num fundo
  da cor da capa (cinza escuro sem capa); letras em japonês, coreano ou chinês usam as fontes do Windows. Tudo é feito no
  computador. Pronto, Esc, fechar a tela cheia ou trocar de música saem do modo.
- **Editar a letra** (o lápis no topo da letra em tela cheia, "Editar letra" no menu da fonte da letra ou na aba Letra da
  página da faixa; só com a música tocando pelo Player): a letra vira uma lista de linhas, cada uma com o tempo dela.
  **Texto**: escreva, corrija, Enter quebra a linha, Backspace no começo junta com a de cima, "Colar a letra" troca tudo pelo
  texto copiado. **Ritmo**: a música volta 1 s antes da linha e repete até a próxima; Espaço marca a linha no instante e passa
  à seguinte, Enter passa sem marcar, Backspace desfaz, ← → acertam a linha em 0,05 s (Shift: 0,5 s), ↑ ↓ trocam de linha.
  "Por palavra" marca palavra por palavra; "Atraso do toque" desconta o tempo da mão. **Guardar** (ou Ctrl S) guarda a edição
  só neste computador, e ela vira a fonte "Sua edição" da música (no menu da fonte dá para voltar a outra). Esc com mudanças
  pede um segundo Esc para descartar; trocar de música descarta com um aviso. **Enviar ao LRCLIB** guarda e mostra o que vai
  (música, artista, álbum, duração, quantas linhas): só com o clique em Enviar a letra vai para o
  [LRCLIB](https://lrclib.net), pública para qualquer app. Precisa de título, artista, álbum e duração; falta algum, o botão
  fica apagado e diz qual.
- **Configurações › Serviços**: a conta e por onde as músicas de cada serviço tocam, e o Soloist do Spotify (chave, ligar, parear,
  desligar, a versão em uso). Se o Soloist que o Spotify publica só fecha sozinho, o Player volta ao anterior ou oferece o do
  Spotifast, se ele estiver neste computador ("Usar esse Soloist": é copiado, e só com a assinatura do Spotify).
- **Sem internet**: uma faixa de serviço é tentada de novo algumas vezes e, se não voltar, a fila para nela com um aviso, em vez de
  passar por todas. Tocar tenta outra vez.
- **Configurações › Letras**: a ordem das fontes (setas), ligar e desligar cada uma (uma fica sempre ligada),
  preferir palavra por palavra, traduzir (e o idioma) e letras latinas.
- **Navegação** (remodelagem, parte 2): três destinos, **Início**, **Buscar** e **Biblioteca** (na lateral da Estante, no trilho com
  nomes ou na barra de baixo), mais a Loja e as Configurações. O serviço é um **filtro** no alto deles: **Tudo**, cada serviço
  ligado (com a marca) e **Neste PC**. Trocar o filtro não troca de página; `Ctrl Tab` passa para o próximo e `Ctrl 1` a `Ctrl 9`
  escolhem o da posição (numa página sem filtro, abrem o Início nele). O filtro fica guardado. Voltar e avançar ficam no topo da
  janela (também `Alt ←`/`Alt →` e os botões laterais do mouse): uma pilha só, em que cada passo lembra a página, o filtro e a
  rolagem. A cor do serviço só aparece na marca. `C` curte a faixa de serviço que toca, e "Fixar na lateral o que está aberto"
  (nos comandos) fixa o álbum, a playlist, o artista ou a faixa da página.
- **Spotify** (F6): o Spotify vem com o app. Sem entrar, ele mostra o cartão "Entre na sua conta
  do Spotify": o botão abre o navegador, quem entra é você, e a senha não passa pelo Player. Depois disso o Player entra
  sozinho (a credencial fica cifrada pelo Windows) e a Loja › Provedores mostra "Conectado como … (Premium)" com Sair. Se
  outro programa usa a porta do login (o Spotifast aberto), o aviso diz qual. Início, Buscar, álbuns, artistas,
  playlists e a Biblioteca da conta (com as Músicas Curtidas) vêm da sua conta, na página Biblioteca e na lateral da
  Estante, junto com o que você salvou no Player. As músicas tocam pelo
  YouTube Music (a mesma música, escolhida por título, artista e duração; a página da faixa diz qual e tem "Procurar outra
  gravação") ou, se você ligar o **Soloist** em Configurações › Serviços, com o som do próprio Spotify: é o player oficial dele, baixado
  do Spotify, e pede Premium, uma chave pessoal sua e parear uma vez pelo app do Spotify. Se o Soloist não tocar, a música vai para o
  YouTube Music com um aviso. O Spotify toca num lugar por vez: tocar aqui para o outro aparelho ([F6](../docs/f6-spotify.md)).
- **Tudo misturado e selos** (remodelagem, parte 3): em Tudo, as prateleiras dos serviços do mesmo tipo (lançamentos, feito para você,
  artistas, paradas...) viram uma só, com os itens intercalados; as outras se intercalam, com o nome do serviço ao lado do título. O Início
  abre com a saudação, os **atalhos** (o que você abriu há pouco e os do serviço) e "Tocadas há pouco". Cada capa leva o **selo** do serviço
  (um disco escuro com a marca), também na lateral, na Biblioteca, na Fila, no Histórico, em "Nesta sessão", na barra de baixo e na Ilha.
  Com o mouse em cima de um cartão, o selo cresce e vira o botão de **tocar** na cor do serviço: toca a faixa, ou o álbum, a playlist e o
  artista sem abrir a página. A **mesma música em dois serviços** aparece uma vez, com os dois selos (o da frente é o que toca);
  Configurações › Serviços escolhe por onde tocar. Na barra, dois selos dizem que a faixa é de um serviço e toca por outro.
- **Páginas dos serviços**: o Início mostra as prateleiras em cartões com capa, que preenchem a largura da página (as capas baixam em segundo plano e
  ficam guardadas na pasta de dados, em `capas`); clicar numa faixa toca a fileira a partir dela, clicar num álbum,
  playlist ou artista abre a página dele. Álbum e playlist: a capa desfocada atrás do cabeçalho, a capa, o tipo, o
  artista como link (ou o dono), o ano, quantas músicas, quanto tempo e quem segue, a descrição, Tocar, Aleatório, curtir
  e as faixas (no álbum com o número, na playlist com a capa e o álbum); no pé do álbum, a data e a gravadora; embaixo,
  mais do artista ou playlists parecidas. Artista: a foto larga atrás do nome, os ouvintes por mês (ou os seguidores),
  Tocar, Aleatório, Seguir e as abas Visão geral (populares com quantas vezes foram ouvidas, o último lançamento, os
  álbuns, singles e quem ouve também curte), Álbuns, Singles e EPs, Coletâneas e Sobre (os números, a biografia e as
  fotos), só as que têm o que mostrar. "Ver no YouTube Music" ou "Ver no Spotify" abre o mesmo artista no outro serviço,
  quando ele existe lá com o mesmo nome. Enquanto o serviço não responde, a página mostra um esqueleto; erro vira frase com
  "Tentar de novo". Em Neste PC, o Início mostra as playlists feitas no Player e as pastas.
- **Biblioteca**: uma só, com o filtro de serviço e as abas Tudo, Playlists, Álbuns, Artistas, Curtidas, Pastas (as músicas do
  computador) e Histórico: o que está nas contas e o que foi salvo no Player, os fixados primeiro (o alfinete aparece sobre a
  capa). Tem filtro de texto, ordem (recentes, nome, artista) e troca entre cartões e linhas.
- **Layout Estante** (F2; Configurações › Aparência › Layout, a aba Layouts da Loja ou `Ctrl L`): a **lateral** com os
  destinos e a sua biblioteca (os fixados, as playlists do Player, o que foi salvo e o que está nas contas, de todos os serviços).
  No centro, o **visual ao vivo**, grande, com a música por cima e o BPM; ao lado dele, a **página**. Arraste a **divisória** entre os
  dois (dois cliques voltam ao padrão; o lugar fica guardado). **Página larga** (`W`, ou o botão no canto da página): a página toma o
  miolo e o visual vira uma tira no alto. **Só o visual** (`X`, o botão de expandir ou dois cliques no visual): a página sai para a direita e o
  visual ocupa a janela; `Esc` ou o botão encolher voltam para a mesma página. O **painel** (`P`, `Q`, `U`) vem fechado: em janela
  grande abre ao lado, nas outras toma o lugar da página até fechar ou abrir outra página. Em janela média a lateral vira um trilho com
  nomes; em janela estreita o visual fica no alto (grande no Início, uma tira nas outras páginas e ao rolar) e os destinos vão para a
  barra de baixo. O Palco (o layout de sempre) continua o padrão.
- **A página sai da frente** (Estante; Configurações › Aparência: nunca, 15 s, 30 s, 1 min ou 2 min): com música tocando e ninguém
  mexendo, fica só o visual com o nome da música, e o cursor some. Mexer o mouse, apertar uma tecla ou parar a música traz a página de
  volta onde estava; o clique que acorda não aperta nada. Não acontece com o painel aberto, escrevendo num campo, com um menu ou no modo edição.
- **Busca única**: o campo do topo (`Ctrl K`, `/`, clicar nele ou em Buscar) procura nos serviços do filtro e nas músicas do computador,
  em abas: Principais (o melhor resultado, músicas, álbuns, artistas, playlists e até 3 comandos), Músicas, Álbuns, Artistas, Playlists
  e Comandos. Começar com `>` mostra só comandos: as setas escolhem e o Enter executa; se a busca foi aberta pelo atalho, o comando
  devolve a página de antes. Em Tudo, os resultados dos serviços e do computador vêm juntos, com selos; quem ainda não respondeu aparece em "Buscando no
  …", e resultado de um texto antigo fica apagado até o novo chegar. Com o campo vazio: as buscas recentes (até 8, em `ajustes.toml`; "Limpar" apaga) e o que foi aberto há pouco. Abrir a
  busca com texto nela o deixa selecionado: a próxima letra troca tudo. Em janela muito estreita o campo fica na própria página.
- **Página da faixa**: o título de uma faixa (nas listas e no melhor resultado) abre a página dela: capa, artistas e
  álbum como links, Tocar (Pausar, se é ela que toca), A seguir, Na fila e curtir. Abas **Letra** (a letra da
  faixa que toca, com a tela cheia e os **Significados** do Genius: o que a comunidade diz de cada trecho, na ordem
  da letra; com a letra à vista no painel, ela fica lá), **Mapa** (a pré-análise:
  energia por trecho calma, agitada ou intensa, drops, a posição de agora, BPM, tom, compasso e duração) e **Parecidas** (só
  com provedor que tenha rádio: o rádio da faixa, com "Tocar rádio" em cima).
- **Rádio**: "Tocar rádio" no menu ⋯ de uma faixa, na aba Parecidas e "Rádio" na página do artista tocam a faixa (ela
  primeiro) e as parecidas que o serviço manda (YouTube Music e Spotify). É sem fim: quando a fila está acabando, o Player
  pede o rádio da última música e acrescenta só as que ainda não vieram. Tocar outra coisa desliga o rádio.
- **Modo preciso** (Ajustes, logo abaixo do que o Modo Escuta ouve; ligado por padrão, `escuta-precisa`): com outro
  app tocando (Spotify, Spotifast, navegador), o Player pega a música do "tocando agora" do Windows e acha a mesma
  gravação: primeiro nas pastas do computador (o arquivo é analisado, nada é baixado), senão num serviço com áudio
  (hoje o YouTube Music, pelo mesmo casador do Match). Pré-analisa e **alinha a análise
  ao som ao vivo**: compara os ataques graves e agudos da análise com o que a escuta ouviu nos últimos 10 s. Alinhado, o
  visual é conduzido como nas músicas do computador (o drop no instante certo, as batidas reais, os trechos), e o
  painel mostra "Pré-analisada", o mapa e o tom. Realinha a cada 10 s e na hora em que a posição do app pula; se a
  versão achada não for a mesma (ao vivo, remix) ou o alinhamento perder a confiança por 30 s, o visual volta ao ao
  vivo. Num trecho que se repete igual, ele espera um trecho único para começar. Nada é salvo além da análise.
  Prova com música de verdade, sem som: `cargo run -p preanalise --example alinhar -- <arquivo ou resposta.json do
  provedor>`.
- **O que está tocando?** (o botão de onda no topo, ao lado do Modo Escuta, o mesmo botão na Ilha, ou a tecla O): reconhece pelo som os últimos
  12 s que a escuta ouviu, pelo algoritmo do SongRec e o Shazam (só a impressão digital vai para o Shazam, nunca o som).
  O resultado aparece num aviso ("É Blinding Lights, de The Weeknd."). **Reconhecer sozinho** (Ajustes do Modo Escuta,
  ligado, `reconhecer-sozinho`): com um app que não diz o que toca (vídeo, jogo, set de DJ), reconhece a cada minuto
  enquanto há som (nunca enquanto a escuta ouve a música do próprio Player); a música reconhecida vira o "tocando agora",
  com a capa, e entra no modo preciso, com o ponto da música que o
  Shazam dá. Quando ela é a mesma que o app diz, o ISRC dela vai para o Match. Sai depois de 15 s de silêncio. Prova sem
  som: `cargo run -p reconhecer --example reconhecer -- <arquivo ou resposta.json do provedor> [segundo]`.
- **Dar nome às músicas sem nome** (Configurações › Reprodução › Músicas do computador; ligado, `etiquetar-sozinho`): as
  músicas do computador sem artista na etiqueta ("Artista desconhecido") são reconhecidas pelo som, uma a cada 20 s, pelos
  12 s do meio do arquivo. O nome, o artista, o álbum e a capa ficam no acervo do Player: **o arquivo não é alterado**, e uma
  nova varredura das pastas mantém o reconhecido. A que não é reconhecida não é tentada de novo.
- **O que o Modo Escuta ouve** (Ajustes): "Todo o PC" (o padrão) ou um app só, escolhido entre os que estão
  com som aberto. Com um app escolhido, o visual ouve só ele (captura por processo do Windows, com os processos
  que o app abre) e o "tocando agora" segue só ele: um anúncio no navegador não mexe em nada de quem escolheu o
  Spotify. Se o app fecha, o topo mostra "Esperando..." e a captura volta sozinha quando ele reabre. Tocando uma
  música do Player, a escuta ouve só ela (ver Volume). Fica em `escuta-app` no `ajustes.toml`.
  Teste manual: `cargo run -p audio --example ouvir_app -- opera.exe spotify.exe` abre e fecha a captura de cada
  app e mostra o nível do som.
- **Músicas** (aba da Biblioteca): escolha pastas ("Adicionar pasta") e o app lê as músicas delas e das pastas
  de dentro. Os arquivos ficam onde estão; o acervo (`biblioteca.db`) só aponta para eles. Cada pasta vira uma
  categoria, como uma playlist, com a contagem ao lado; "Todas" junta as pastas sem repetir música (mesmo título,
  artista e duração contam como a mesma, inclusive cópias e pastas uma dentro da outra). O botão de tirar aparece
  na pasta escolhida. A busca acha por título, artista ou álbum, sem acento nem maiúscula, dentro da categoria
  escolhida; aceita acentos com tecla morta e colar (`Ctrl V`). Clicar numa música toca, e a lista inteira vira
  a fila ("Tocar tudo" começa do início). O dock controla (tocar/pausar, anterior, próxima; "anterior" volta ao
  começo depois de 3 segundos) e um clique no mapa de energia vai para aquele ponto. "Atualizar" varre de novo:
  o que é novo entra, o que sumiu do disco sai.
- **Álbuns e artistas**: o seletor Músicas | Álbuns | Artistas agrupa a categoria escolhida pelas etiquetas;
  escolher um álbum ou artista filtra a lista, com um chip para tirar o filtro.
- **Playlists**: "+ Playlist" cria uma (o nome aceita acentos e colar). Passando o mouse numa música aparecem
  três botões: tocar a seguir, pôr no fim da fila e pôr numa playlist (a janela lista as playlists e cria uma
  nova). Cada playlist vira uma categoria, na ordem em que as músicas entraram; dentro dela, o X da linha tira a
  música. Na playlist escolhida, "Renomear" troca o nome (pela mesma janela) e o X apaga, com confirmação ("Apagar?").
  Ficam no `biblioteca.db` (tabelas `playlists` e
  `playlist_itens`), guardando o caminho dos arquivos.
- **Barra de baixo**: a capa e o título da música do Player levam ao álbum (ou à página da faixa), o artista à página dele, e o coração
  curte a faixa de serviço. À direita: letra, fila, painel, volume e **⋯** (tela cheia, letra em tela cheia, janela mini, Ilha, saída de som
  do Windows; em janela estreita, também o que não coube na barra). O som de outro app (Modo Escuta) não tem links.
- **Painel em abas**: **Agora** (os módulos), **Fila** e **Letra**. `Q` e `U` abrem a fila e a letra ao lado da página e voltam com a mesma
  tecla. Sem lugar para elas (o Palco em janela estreita), abrem a página da Fila e a letra em tela cheia.
- **Menu do botão direito** (ou o ⋯ das linhas e dos cartões): tocar, tocar em seguida, pôr no fim da fila ou numa playlist, curtir ou
  salvar, fixar, ver a faixa, ir ao álbum ou ao artista, tocar ou procurar no outro serviço e, quando duas versões foram juntadas por engano,
  "Não são a mesma música". Na fila, subir, descer e tirar; no visual, trocar de visual, as cores e o modo seguro. Só aparece o que vale
  para o item; as setas, `Enter` e `Esc` funcionam nele.
- **Fila** (`Q` ou o botão no dock): o que já tocou (esmaecido), a de agora e o que vem
  depois. Clicar pula para a música; com o mouse em cima (ou no menu), subir, descer e tirar. "Limpar a seguir" deixa só a de
  agora. Tirar uma música, limpar a fila, tirar uma música de playlist, tirar uma pasta ou apagar uma playlist
  mostram um aviso com **Desfazer** (6 segundos; `Ctrl Z` também vale). **Aleatório** (`S`) embaralha o resto
  mantendo a de agora, e desligar volta à ordem original.
  **Repetir** (`R`) passa por não, a fila e a música. Os dois ficam no dock quando uma música local toca e são
  lembrados nos ajustes.
- **Reprodução** (Ajustes, "Músicas do computador"): a próxima música já fica aberta e entra **sem intervalo**
  (discos ao vivo e mixados ficam inteiros). **Crossfade** de 2 a 12 s, com curvas de mesma potência (só quando
  o arquivo informa a duração). **Volume igualado** pelo ReplayGain das etiquetas (`REPLAYGAIN_TRACK_GAIN` e
  `REPLAYGAIN_TRACK_PEAK`), sem passar do pico; arquivo sem ReplayGain toca como está. **Equalizador** de 10
  bandas (31 Hz a 16 kHz, ±12 dB): presets, ou clique e arraste nas barras. No fim um limitador suave impede que
  ganho, equalizador e crossfade estourem. Valem só para as músicas do computador: o som dos outros apps não
  passa pelo tocador.
- **Sensibilidade do Modo Escuta**: o som entra no nível em que o diretor foi calibrado, e um ganho automático
  sobe fontes baixas (Spotify e YouTube igualam o volume em -14 LUFS; o volume do app baixa mais) até 12 dB,
  sem mexer em música já alta nem em silêncio. A fase da batida segue os bumbos.
- **De onde vem o "tocando agora"**: a tela mostra quem está tocando. Pausou a música local e deu play no
  Spotify, a tela e os controles (dock, teclas do app, bandeja e botões da barra de tarefas) passam para o
  Spotify; voltou a tocar a local, voltam para ela. Com as duas tocando, vale a que começou por último; com as
  duas paradas, a que tocou por último. A sessão que o próprio Player publica no Windows não conta como "outro
  app". Do lado do Windows, quando o app "atual" está parado e outro está tocando, o Player acompanha o que toca.
- **Só mídia de verdade**: apps que abrem uma sessão de mídia no Windows sem tocar música (o Riot Client, por
  exemplo: o título é o nome do app, sem artista, álbum nem duração) são ignorados na tela, no histórico, no
  Last.fm e no Discord. "Nesta sessão" só registra uma música depois de 4 segundos tocando com som.
- **Saída de som trocada** (fone desligado, outra caixa como padrão): a música local continua na saída nova, do
  mesmo ponto e no mesmo estado (tocando ou pausada).
- **Pasta fora do ar** (pendrive ou HD externo desligado): "Atualizar" pula a pasta e mantém o que já estava
  guardado, em vez de apagar as músicas dela.
- **Com a janela escondida ou minimizada**, o player local continua atendido (a fila anda, as teclas de mídia e a
  bandeja respondem): um relógio de 200 ms faz o que antes só acontecia no desenho.
- **Pré-análise** (músicas do computador): antes de tocar, o app analisa o arquivo inteiro com a receita da prévia
  (batidas por programação dinâmica, o compasso de 3 ou 4 tempos (valsas e 6/8 em 3) com o tempo forte, clareza do pulso, trechos pela novidade, energia
  calibrada no corpus, drops no ataque exato, tom) e guarda em `analises.db` (refaz se o arquivo mudar). Durante a
  música, o visual é conduzido por essa linha do tempo: o pump cai em cada batida, mais forte no tempo forte; o
  drop, no instante dele; a subida começa até 16 s antes; o módulo Ritmo mostra um ponto por tempo (3 ou 4), acende o certo e mostra
  o tom (com a notação Camelot). A música de agora e as duas seguintes vêm
  primeiro; o resto da biblioteca é analisado aos poucos, em prioridade baixa (Ajustes, "Analisar a biblioteca",
  com o andamento). Com a análise pronta: o mapa de energia do dock aparece inteiro desde o começo; a "Estrutura
  da faixa" mostra a música toda (o que tocou, o de agora, o que vem), marca os drops e diz quanto falta para o
  próximo; o BPM fica firme; e o visual se prepara nos 4 segundos antes do drop e acerta o momento dele (ao vivo,
  o drop só é percebido depois). Música sem ReplayGain ganha o volume igualado pela sonoridade medida (nível
  de referência -18 LUFS, sem passar do pico).
- **A música local aparece no Windows** como a de qualquer app (controle de mídia do sistema), com a capa
  embutida no arquivo (gravada na pasta temporária `TccPlayer`): as teclas de mídia do teclado funcionam, e o
  histórico, a letra, o Last.fm e o Discord a enxergam sem código próprio. O visual reage porque ouve o que sai
  do computador.
- **Histórico** (aba da Biblioteca): o que tocou com o Player aberto, por período (hoje, 7 dias, 30 dias, tudo): tempo
  ouvido e comparação com o período anterior, músicas, artistas, BPM e energia médios, dias seguidos com música,
  horas do dia, mais ouvidos e as últimas músicas. Uma música entra depois de 30 segundos ouvidos (ou da metade,
  se for curta); pausa e silêncio não contam. Funciona com a janela minimizada.
- **Barra de tarefas**: ao passar o mouse no ícone do app, a miniatura tem os botões anterior, tocar/pausar e
  próxima.
- **Bandeja**: um ícone ao lado do relógio mostra o nome da música; clicar traz a janela, e o botão direito abre
  o menu (mostrar, tocar ou pausar, próxima, anterior, sair). Com "Continuar na bandeja" ligado nos Ajustes
  (desligado por padrão), fechar a janela só a esconde: o app segue ouvindo e contando o histórico.
- **Ilha** (opcional, desligada por padrão: tecla `D`, o ⋯ da barra de baixo ou Configurações ›
  Ilha): um entalhe preto preso ao topo da tela, com "ombros" curvos que o ligam à borda (no estilo do Nusa e do
  island), por cima de tudo e sem roubar o foco. Fechada, mostra a capa e o som em barras na cor do visual. Avisa
  por um instante a música nova, o volume e, nas músicas pré-analisadas, a contagem "Drop em 3, 2, 1".
  - **Abre na hora** com o mouse em cima e fecha logo depois de ele sair (só o tempo da animação). Cresce com um
    leve quique e encolhe sem quique; some encolhendo para a borda.
  - **Páginas** quando aberta: *Tocando* (capa grande, título, progresso, controles, abrir o Player), *Letra* (a linha
    cantada grande, enchendo como num karaokê, entre a anterior e as próximas; a troca de linha rola numa mola e a
    linha que chega cresce e acende), *Visual* (o visual de verdade, reagindo ao som, num recorte da Ilha, com a
    escolha entre Spectral, Fluxo e Barras; ele é preparado em segundo plano quando a Ilha abre, então chegar à
    página não trava), *Ritmo* (BPM, energia, estrutura da faixa, contagem do drop e tom) e
    *Ajustes* (cores reativas, modo seguro, tema, tamanho, trava, monitor, abrir ao pairar e abrir as
    Configurações; o que está ligado fica branco, como no painel). Troca pelas abas, arrastando o conteúdo para o
    lado ou com a roda do mouse.
  - **Arrastar é sempre livre.** Travada (o padrão), a Ilha desliza ao longo da borda em que está; puxada para dentro
    da tela, estica um pouco e volta. **Destravada** (o cadeado no alto da Ilha aberta), vai para qualquer canto:
    perto de uma borda (topo, embaixo, esquerda, direita) gruda nela; largada no meio, fica solta; travar a devolve à
    última borda. Ela lembra onde ficou. "Voltar ao centro do topo" e as quatro bordas também nas Configurações.
  - **Dos lados, vira uma barra lateral**: fechada, uma aba estreita; aberta, uma coluna com as abas num controle
    segmentado, a capa do maior tamanho que cabe, nome, progresso, controles centrados e, embaixo, de onde vem o som
    e "abrir o Player". Ritmo e Ajustes também se arrumam na vertical.
  - **Mais de um monitor**: arrastando, a Ilha passa para o monitor em que o mouse está (travada, na mesma borda) e
    fica nele. Também dá para escolher nas Configurações (Do Player, Monitor 1, Monitor 2...), pelo bloco Monitor
    da página Ajustes da Ilha ou pela barra de comandos ("Mandar a Ilha para o outro monitor").
  - **Tamanhos**: mínima (fechada só com o som em barras), padrão e grande.
  - **Sai do caminho** com jogo, vídeo ou apresentação em tela cheia, com o Player maximizado ou em tela cheia na
    frente e depois de 30 s parada; segue funcionando com a janela minimizada ou na bandeja. Fora da forma, os
    cliques passam para o que está embaixo. O × da Ilha aberta a fecha. Respeita o modo seguro e o "Efeitos de
    animação" do Windows.
- **Nos serviços** (F1): com provedores instalados em `<pasta de dados>/provedores/<nome>/` (o `provedor.toml` e o
  programa), a busca também pergunta a eles. Na aba Pastas da Biblioteca, "Buscar \"…\" nos serviços" leva à página Buscar com o
  mesmo texto; lá, clicar numa faixa toca (os resultados viram a fila), e dá para pôr a seguir ou no fim da fila, ao
  lado das músicas do computador. A faixa toca pela rede, com a pré-análise (visual, BPM, drops) feita do mesmo endereço, e a
  seguinte entra sem intervalo. Um provedor que trava é reaberto sozinho.
- **YouTube Music** (F3): vem pronto com o app, sem conta. A busca traz faixas, álbuns, artistas e playlists dele
  (cada tipo pedido ao mesmo tempo, com prazo de 8 s cada), e as faixas tocam inteiras, com capa, visual, BPM, tom e drops da pré-análise. Na Loja, aba Provedores, ele
  aparece como "Vem com o app" (dá para desligar). **A conta (opcional)**: na Biblioteca do YouTube Music, "Entre na
  sua conta" explica como copiar o cabeçalho Cookie do navegador (F12, Rede, um pedido a music.youtube.com) e
  "Colar os cookies copiados" o manda direto ao provedor (também vale um `cookies.txt` exportado). Ele fica cifrado
  neste computador e só vai ao YouTube. Com a conta, a Biblioteca traz as Músicas curtidas, o Histórico e as playlists,
  álbuns e artistas salvos, e as playlists privadas abrem. Se o YouTube recusar os cookies depois, a conta sai e o
  cartão volta.
- **SoundCloud** (fase 3): também vem pronto com o app, sem conta. Busca (faixas, perfis, álbuns e playlists),
  Início (as seleções do SoundCloud), álbum, playlist, artista e rádio (as relacionadas). Quase todas as faixas
  chegam em pedaços (HLS sem cifra); o Player os lê como um arquivo só, com pulo para qualquer ponto e pré-análise.
  A faixa que é só a prévia de 30 s (SoundCloud Go+) ou que vem cifrada não toca, e o aviso diz por quê.
- **Rádios** (fase 3): rádios ao vivo da internet pelo Radio Browser, um diretório aberto e gratuito, prontas com o app.
  Busca pelo nome e pelo gênero; no Início, as mais ouvidas no Brasil e no mundo e prateleiras de Pop, Rock,
  Eletrônica, Lo-fi, Jazz e Sertanejo. Tocam MP3 e AAC (inclusive AAC+); a barra mostra o mapa de energia rolando, sem
  tempo total, e o visual reage ao som de verdade. Uma conexão que cai é reaberta sozinha, e a memória guarda só uns
  2 MB do que passou. A rádio não é pré-analisada (não tem fim).
- **Podcasts** (fase 3): prontos com o app. A busca e as paradas (os mais ouvidos no Brasil e nos Estados Unidos) vêm da
  API pública da Apple, e os episódios, do feed RSS de cada programa (até os 300 mais novos). A página do programa é a de
  lista, com o rótulo "Podcast", a descrição, "N episódios" e o dia de cada episódio no lugar do álbum. Um episódio toca
  como uma faixa, com pulo para qualquer ponto; o que passa de 20 min não é pré-analisado. Os podcasts do YouTube Music
  ainda não abrem (ficam de fora da busca dele).
- **Configurações** (`Ctrl ,` ou o botão de controles na barra lateral): uma página com seções (Geral, Aparência,
  Visual, Som, Ilha, Atalhos, Sobre). Larga, as seções ficam numa coluna à esquerda; média, viram fichas no topo;
  estreita, a página vai para a área do painel e rola inteira, com o visual em cima. As mudanças valem na hora e
  ficam guardadas. Trocar o tema muda as cores na hora (o tom do dock acompanha em cerca de 0,15 s).
- **Janela mini** (`N`, ou o ⋯ da barra de baixo): a janela encolhe para o canto da tela e fica por cima das outras,
  só com o visual e a faixa. Com o mouse em cima aparecem os controles (anterior, tocar/pausar, próxima) no
  canto de baixo à direita, o nome do visual (clicar troca) e o botão de voltar ao tamanho de antes; ao tirar o
  mouse eles somem na hora. Em janela estreita os controles sobem para o meio e o título fica com a largura
  toda; em janela baixa o artista e a origem saem. Arrastar em qualquer outro ponto move a janela; `N` ou `Esc`
  também voltam, e `F` sai direto para a janela maximizada.
- **Dicas nos ícones**: parar o mouse num botão de ícone (dock, barra lateral, topo, visual, Letra) mostra o
  nome curto do que ele faz e o atalho, quando há. O texto acompanha o estado ("Tocar" vira "Pausar"). A dica
  fica acima do botão, centralizada nele, para não cobrir os vizinhos; desce para baixo só quando não há espaço
  em cima (os botões da janela) e vai para o lado na barra lateral. Não aparece na janela mini. Dá para
  desligar em Ajustes, "Dicas dos botões" (`ajuda.dicas` na barra de comandos).
- **Relatório de diagnóstico** (Ajustes, em Sobre): copia versão, sistema, placa de vídeo, saída de som, ajustes
  e o fim do registro, com o nome do usuário do Windows apagado.
- **Comandos**: na busca do topo (`>` ou a aba Comandos), qualquer comando pelo nome, sem acento nem maiúscula. Com o visual sozinho na
  tela (tela cheia, letra), `Ctrl K` abre a barra de comandos por cima.
- **Loja**: temas, skins, layouts e pacotes se aplicam com um clique; os módulos do painel entram e saem por lá.
  A aba **Provedores** mostra os provedores instalados (situação, versão e o que cada um sabe fazer), liga e
  desliga cada um (desligado, o programa dele fecha e a busca não pergunta a ele; a escolha fica guardada), instala
  de uma pasta (a mesma pasta de novo atualiza) e remove, com "Desfazer" no aviso. "Abrir a pasta dos provedores"
  mostra onde eles ficam.
- **Módulos com ficha**: quem faz mais que desenhar (usa a internet, entra numa conta) se descreve num manifesto
  (`recursos/modulos/*.toml`): identidade e a lista de ações que pede, de um catálogo fechado, cada uma com o
  motivo escrito pelo autor. A ficha na Loja mostra isso, destaca as ações críticas e só libera "Instalar"
  depois de marcada a caixa "Li o que este módulo faz". O que foi aceito fica em `modulos.toml`; uma versão nova
  só se aplica sozinha se não pedir nada além disso (`Aceite::mudancas`). A Letra é o primeiro módulo assim:
  não busca nada antes de instalada.
- **Last.fm** (módulo): depois de instalado, "Conectar conta" na ficha abre a página do Last.fm no navegador para
  autorizar; o app nunca vê a senha. A autorização fica em `lastfm.cofre`, cifrada pelo Windows para o usuário
  atual. O app avisa quando a música começa e faz o scrobble quando ela passa da metade ou de 4 minutos (faixas
  de até 30 s não contam; pausa e silêncio também não). Sem internet, até 50 scrobbles esperam e são reenviados
  a cada minuto. Sem artista (título vindo do navegador) a faixa não é enviada. Se o app de origem já envia ao
  Last.fm, a música conta duas vezes: desligue num dos dois.
- **Discord** (módulo, versão 1.1.0): mostra a música no perfil ("Ouvindo"), com a capa do álbum, a foto do
  artista no canto, o nome do álbum ao passar o mouse e a barra de progresso; título e artista viram links para o
  Last.fm. Fala com o Discord aberto neste computador e busca a capa na busca pública do Deezer (vão o título e
  o artista; sem conta nem chave). O Player lê a resposta do Discord: se ele recusar o cartão, o motivo aparece
  na ficha. O cartão some quando a música pausa. Não aparece? No Discord, ligue "Privacidade de atividade >
  Compartilhar sua atividade detectada".
- **Versões novas de módulo**: a que não pede nada além do que foi aceito se aplica sozinha; a que pede mais
  (como o Discord 1.1.0, que passou a usar a internet) fica parada até a pessoa aceitar na ficha ("Aceitar e
  atualizar").
- **Chaves dos serviços**: não ficam no código. O Last.fm precisa de `LASTFM_API_KEY` e `LASTFM_API_SECRET`
  (criadas em <https://www.last.fm/api/account/create>) e o Discord de `DISCORD_APP_ID` (o "Application ID" de
  um aplicativo criado em <https://discord.com/developers/applications>; o nome dele é o que aparece no cartão).
  Valem as variáveis de ambiente presentes ao abrir o app; se não houver, as que existiam na compilação. Sem
  elas a ficha do módulo avisa que ele não está configurado.
- **Skin imersiva** (`I`): o visual ocupa a janela inteira e o painel, o dock e o topo viram vidro por cima dele.
- **Medidas**: texto de 16 px (14 no apoio), ícones de 24, linhas de 64 e capas arredondadas, iguais em todas as telas.
- **Volume** no dock (e `Ctrl ↑/↓`, `M`): com uma música do Player na tela (arquivo, YouTube Music ou Spotify pelo Soloist), é o volume
  **só da música**: o jogo e o resto do PC não mudam, e o visual e a pré-análise não sentem, nem no 1 ou no mudo. Ele fica
  guardado, e mexer no misturador de volume do Windows também move a barra quando toca o Soloist. Com a música de outro app (Modo
  Escuta), continua sendo o volume do PC; a dica da barra diz qual é.
- **O que o visual ouve**: com uma música do Player, só ela (o topo diz "Ouvindo o Player" ou "Ouvindo Soloist"), mesmo com "todo o
  som" escolhido; com a de outro app, o que você escolheu.
- **Cores reativas**: o dock e o alto do painel acompanham a cor da energia. No tema Mono tudo fica sem cor,
  inclusive as capas.
- **Micro-interações** (artefato "Micro-interações do Player"): botões afundam ao pressionar, o play vira pause
  ponto a ponto, marcadores de aba deslizam, os dígitos do BPM rolam, o título entra a cada troca de faixa, o
  logo e o ponto da energia pulsam uma vez por compasso (nunca no modo seguro), o volume estica nas pontas. Com o
  "Efeitos de animação" do Windows desligado (ou o modo seguro), nada desliza: tudo vai direto ao estado final.
- **Fontes**: Instrument Sans (texto e títulos estreitos), Doto (números) e Fragment Mono, embutidas. Ficam em
  `recursos/fontes`, geradas por `gerar.py` a partir das fontes do Google Fonts (licença OFL).

Para mexer nas animações: `player/src/anim.rs` guarda os valores que perseguem um alvo, e cada tela pede o valor
do quadro com `anim.seguir(chave, alvo, tempo)`.

## Comportamento em falhas

- Sem saída de áudio, ou saída trocada/desconectada: avisa no topo e tenta de novo a cada 2 segundos.
- Sem placa de vídeo compatível, ou driver reiniciado: a interface abre e explica no lugar do visual; tenta recriar.
  A skin imersiva volta à padrão enquanto o visual não existe.
- Ajustes corrompidos: o arquivo é guardado como `.corrompido` e o app abre com os padrões.
- Sem pasta de dados: o app funciona, só não lembra os ajustes.
- Aberto de novo com o Player já aberto (na mesma pasta de dados): o que estava aberto vem para a frente, saindo da bandeja
  se preciso, e a cópia nova fecha.
- O tocador do Spotify (Soloist) cai no meio de uma música: ela continua pelo outro serviço do ponto em que estava.
- Uma playlist maior do que o serviço manda (o Spotify, até 2000): o fim da lista diz quantas aparecem de quantas.
- Sem controle de volume no sistema: a barra de volume fica apagada.
- Sem pasta de dados ou com o banco estragado: o histórico fica desligado (ou recomeça vazio, guardando o
  arquivo antigo como `.corrompido`) e a Biblioteca avisa.
- Sem internet: o módulo Letra avisa e tenta de novo a cada 20 segundos. "Não tem letra" vale por um dia. Uma
  fonte fora do ar é pulada; a letra só falha se todas falharem. Sem a tradução, a letra aparece sem ela.
- Sem barra de tarefas ou bandeja (o Windows recusou a ligação): o app abre sem os botões, sem o ícone e sem a
  janela mini, e fechar a janela sempre encerra.
- Só uma cópia do app roda por vez. A variável de ambiente `TCCPLAYER_DADOS=<pasta>` troca a pasta de dados e
  deixa uma segunda cópia rodar ao lado (para testar sem tocar nos ajustes e no histórico de sempre). Para
  testar o player: `TCCPLAYER_MUDO=1` toca sem som e `TCCPLAYER_PASTA=<pasta>` já põe uma pasta na biblioteca.

Dados do usuário ficam em `%APPDATA%\TccPlayer` (`ajustes.toml`, `modulos.toml`, `historico.db`, `biblioteca.db`, `lastfm.cofre` e `registros\player.log`). Nenhum
áudio é gravado nem enviado para fora. O histórico fica só no computador. Da letra saem a busca (título,
artista, álbum, duração e o id do vídeo do YouTube Music, para a Better Lyrics, a Unison e o LRCLIB) e, com a
tradução ligada, as linhas da letra para a Unison; só com o módulo Letra ligado.

- **Janela estreita**: com a Biblioteca ou a Loja aberta no layout empilhado, a página fica com o meio inteiro (o
  painel de módulos sai), sem a descrição, e os botões de texto do topo dela viram só ícone, com a dica.

## Atalhos

**Tamanho da interface** (Configurações › Aparência, ou `Ctrl +` e `Ctrl −`): 90, 100, 110 ou 125%. Letras, ícones e espaços crescem
juntos, e a janela muda de arranjo como se fosse menor (em 125%, uma janela de 1440 já mostra o trilho no lugar da lateral). A Ilha tem o tamanho dela.

**Pelo teclado:** `Tab` e `Shift Tab` andam pelos botões, abas, filtros, cartões e linhas (navegação, topo, página, barra), com um anel em
volta do que está focado; a página rola sozinha até ele. `Enter` ou espaço clicam nele, e `Esc` volta ao jeito de sempre. Um clique
do mouse também volta. Tocar a seguir e pôr na fila, que aparecem com o mouse em cima de uma linha, estão no ⋯ dela.

Espaço tocar/pausar · Ctrl ←/→ faixa anterior/próxima · Ctrl ↑/↓ volume · M mudo · F tela cheia · P painel ·
Ctrl K ou / buscar · Ctrl , ajustes · V próximo visual · 1/2/3 escolher o visual · T próximo tema · I imersivo ·
E editar o layout · N janela mini · D Ilha · H Início · B Biblioteca · L Loja · S aleatório · R repetir · Q fila · U letra no painel ·
Y letra em tela cheia · Alt ←/→ voltar e avançar · Ctrl Tab próximo filtro de serviço · Ctrl 1–9 o filtro da posição ·
Ctrl L trocar o layout · X só o visual (Estante) · W página larga (Estante) · Ctrl +/− tamanho da interface · C curtir a faixa que toca · Esc fechar/voltar. As teclas de uma letra não valem enquanto um campo de texto está ativo. Cada atalho chama um comando com nome (`player.tocar-pausar`,
`layout.editar`…), o mesmo que os botões e a barra de comandos usam. A lista inteira está em
`crates/nucleo/src/comando.rs`.

## Ainda não tem

Captura por app (hoje é o som do sistema inteiro), no player: tela da fila, tocar sem intervalo entre faixas,
normalização de volume, equalizador, crossfade, capa da música local no controle do Windows, playlists e
visões por álbum e artista; retrospectiva do ano, download de módulos
pela Loja (catálogo assinado), skins carregadas de arquivo, ir a um ponto da música pelo mapa de energia (e a
lupa ao passar o mouse), arrastar o visual para trocar de lado (há o botão "Trocar de lado"), medidor de flashes,
ajuste de sincronia para fone Bluetooth e CI. A Biblioteca abre uma folha dizendo o que vem.
