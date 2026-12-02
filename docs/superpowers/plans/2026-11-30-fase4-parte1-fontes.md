# Fase 4, parte 1: fontes novas de letra — plano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a letra vem de mais fontes (Spotify, YouTube Music, legendas, NetEase, QQ, KuGou, AMLL, Genius), a pessoa escolhe
outra fonte quando a letra veio errada, e a página Letra mostra os significados do Genius.

**Architecture:** as fontes sem sessão entram no crate `letras` (como Better Lyrics, Unison e LRCLIB). As que precisam da sessão
de um serviço passam por um pedido novo `letra` no protocolo dos provedores; o Player monta, para cada uma, uma "pergunta" que a
thread das letras chama dentro da cadeia. A cadeia passa a anotar o que cada fonte respondeu, e a escolha da pessoa fica no
`historico`.

**Tech Stack:** Rust 2024, `ureq` 2 (as fontes), `serde_json`, `base64` (KuGou), `librespot-core` (Spotify), `rustypipe` 0.11
(YouTube Music), GPUI 0.2.2.

**Spec:** [`docs/superpowers/specs/2026-11-29-fase4-letras3-design.md`](../specs/2026-11-29-fase4-letras3-design.md), parte 1.

## Global Constraints

- Regras do AGENTS.md: comentários e nomes em português; medidas por `ui/medidas.rs`; texto com "…" por `ui::linha`; sem " · "
  separando dados; lints do workspace (sem `unwrap`/`expect` fora dos testes).
- O agente HTTP das letras é o de hoje (`Player-Escuta/<versão>`); nada da pessoa vai junto além de título, artista, álbum,
  duração e ids da faixa.
- **Nunca uma letra de verdade nos testes nem nos documentos** (regra 5): respostas inventadas.
- Ordem padrão das fontes: Better Lyrics, Unison, Spotify, AMLL, LRCLIB, NetEase, QQ, KuGou, YouTube Music, Legendas do YouTube,
  Genius.
- Uma fonte pela rede tem no máximo 3 s; um 429 deixa a fonte de lado pelo `Retry-After` (piso 60 s, teto 1 h).
- Sincronizada ganha de texto; "preferir palavra por palavra" pergunta a mais; de duas só de texto, a mais longa.
- As fontes do provedor só valem para faixas que ele conhece (Spotify: faixas do Spotify; YouTube Music e legendas: faixas de lá
  ou com par de lá pelo Match). Legendas automáticas ficam de fora; as de outro serviço só com a mesma duração (±3 s).
- `cargo fmt --all`, `cargo clippy --workspace --all-targets` sem aviso, `cargo test --workspace` passando; release
  atualizada no fim (player + provedores).

## Review Focus

1. Música do computador ou de rádio/podcast (sem serviço de letra): as fontes do provedor são puladas, sem atraso nem erro.
2. Provedor fechado ou lento no meio da cadeia: a pergunta desiste em 3 s e a cadeia segue com as da internet.
3. Escolher uma fonte enquanto a faixa troca: a escolha vale só para a chave em que foi feita, nunca para a próxima faixa.
4. Letra guardada antes desta parte (fonte `better-lyrics`, `unison`, `lrclib`, `manual` ou nenhuma): continua aparecendo e o
   menu mostra a fonte certa.
5. A ordem gravada nos ajustes de quem já tinha o app (só as 3 de antes): as novas entram no fim, ligadas.

---

### Task 1: as fontes novas no tipo `Fonte`, a cadeia que anota as respostas

**Files:**
- Modify: `app/crates/letras/src/fontes.rs`, `app/crates/letras/src/lib.rs`
- Modify: `app/crates/nucleo/src/ajustes.rs` (`FONTES_DE_LETRA`)

**Interfaces:**
- Produces:
  - `Fonte` com as variantes `BetterLyrics, Unison, Spotify, Amll, Lrclib, Netease, Qq, Kugou, YoutubeMusic, Legendas, Genius`;
    `Fonte::TODAS: [Fonte; 11]` nessa ordem; chaves `better-lyrics, unison, spotify, amll, lrclib, netease, qq, kugou,
    youtube-music, legendas-youtube, genius`; nomes `Better Lyrics, Unison, Spotify, AMLL TTML DB, LRCLIB, NetEase, QQ Música,
    KuGou, YouTube Music, Legendas do YouTube, Genius`.
  - `Fonte::do_provedor(self) -> bool` (verdadeiro para `Spotify`, `YoutubeMusic`, `Legendas`).
  - `pub fn achada_do_formato(conteudo: &str, formato: &str) -> Achada` (o `da_unison` de hoje, renomeado e público; formatos
    `"ttml"`, `"lrc"`, `"plain"`/`"texto"`).
  - `pub enum Respondeu { Achou { nota: u8, linhas: usize }, NaoAchou, ForaDoAr }` e
    `pub struct Cadeia { pub melhor: Option<Achada>, pub achadas: Vec<Achada>, pub respostas: Vec<(Fonte, Respondeu)> }`.
  - `em_cadeia(perguntar, ordem, preferir_palavra) -> Resultado<Cadeia>` (mesma regra de hoje; `Err` só quando todas falharam por
    rede; `respostas` na ordem perguntada; as não perguntadas não aparecem).
  - `Achada::linhas(&self) -> usize` (linhas da sincronizada, senão do texto).
  - `Achada.legendas: Vec<(String, String)>` (idioma e nome das legendas escritas por gente que o vídeo tem; vazio fora das
    legendas do YouTube).
  - `nucleo::ajustes::FONTES_DE_LETRA` com as 11 chaves na ordem padrão.

- [ ] **Step 1: testes que falham** em `fontes.rs`:
  - `ordem_padrao_e_chaves`: `Fonte::TODAS.len() == 11`; `Fonte::da_chave("legendas-youtube") == Some(Fonte::Legendas)`; cada
    chave volta à sua fonte; `Fonte::Spotify.do_provedor()` e `!Fonte::Netease.do_provedor()`.
  - `a_cadeia_anota_cada_resposta`: com Better Lyrics `Ok(None)`, Unison `Err(Rede)`, Spotify por linha (2 linhas) →
    `respostas == [(BetterLyrics, NaoAchou), (Unison, ForaDoAr), (Spotify, Achou { nota: 2, linhas: 2 })]`, `melhor` do Spotify,
    `achadas.len() == 1`.
  - `de_duas_so_de_texto_fica_a_mais_longa`: LRCLIB texto de 2 linhas, Genius texto de 5 → `melhor` do Genius.
  - Os testes antigos (`para_na_primeira...`, `fonte_fora_do_ar...`, `formatos_da_unison` com `achada_do_formato`) passam a ler
    `Cadeia.melhor`.
  - Em `ajustes.rs`: `ordem_antiga_ganha_as_fontes_novas_no_fim`: `letra_fontes = ["lrclib","unison","better-lyrics"]` →
    depois de `validar()`, as 3 primeiro nessa ordem e as outras 8 depois, na ordem padrão.
- [ ] **Step 2:** `cargo test -p letras -p nucleo` → falha por não compilar.
- [ ] **Step 3:** implementar. `Cliente::em_cadeia` passa a responder `Ok(None)` para as fontes que ainda não existem (as tarefas
  2 a 4 preenchem); as do provedor também `Ok(None)` aqui (quem as pergunta é o Player, tarefa 8).
- [ ] **Step 4:** `cargo test -p letras -p nucleo` → passa. Os usos de `em_cadeia` no `player` passam a ler `.melhor` (só para
  compilar; a tarefa 8 usa o resto). `cargo build -p player` passa.
- [ ] **Step 5:** commit `feat(letras): fontes novas no tipo e a cadeia que anota as respostas`.

### Task 2: NetEase, QQ e KuGou

**Files:**
- Create: `app/crates/letras/src/asiaticas.rs`
- Modify: `app/crates/letras/src/fontes.rs` (chamar no `em_cadeia`), `app/crates/letras/Cargo.toml` (`base64.workspace = true`
  ou a versão do lock)

**Interfaces:**
- Consumes: `Achada`, `Fonte`, `Pedido`, `Cliente` (o `agente`).
- Produces:
  - `pub(crate) fn melhor_pela_duracao<T>(nossa: Option<f64>, candidatos: &[T], duracao: impl Fn(&T) -> Option<f64>) -> Option<&T>`
    (como o `best_by_duration` do limusic: sem duração nossa, o primeiro; senão o mais perto dentro de 8 s; candidato sem
    duração fica por último, sem sair).
  - `Cliente::netease(&self, p: &Pedido) -> Resultado<Option<Achada>>` e `Cliente::netease_id(&self, p) -> Resultado<Option<u64>>`
    (o id serve à AMLL).
  - `Cliente::qq(&self, p)`, `Cliente::kugou(&self, p)` (mesma assinatura do `netease`).
  - Leituras puras, testadas sem rede: `ids_do_netease(json) -> Vec<(u64, Option<f64>)>`, `lrc_do_netease(json) -> Option<String>`,
    `candidatos_do_qq(json)`, `lrc_do_qq(json)`, `candidatos_do_kugou(json)`, `lrc_do_kugou(conteudo_base64) -> Option<String>`.
- Endereços (do limusic `lyrics.rs`): NetEase `POST https://music.163.com/api/search/get` (`s`, `type=1`, `limit=10`) e
  `GET https://music.163.com/api/song/lyric?id=<id>&lv=1&kv=1&tv=-1`, com `Referer: https://music.163.com/`, duração em ms;
  QQ `GET https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?format=json&key=<consulta>`, depois
  `fcg_play_single_song.fcg?format=json&songmid=<mid>` (duração `interval` em s) e
  `https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid=<mid>&format=json&nobase64=1`, com `Referer:
  https://y.qq.com/`; KuGou `https://songsearch.kugou.com/song_search_v2?keyword=<consulta>&page=1&pagesize=5` (`Duration` em
  s, `FileHash`), `https://krcs.kugou.com/search?ver=1&man=yes&client=mobi&hash=<hash>` (`candidates[0].id`, `accesskey`) e
  `https://lyrics.kugou.com/download?ver=1&client=pc&id=<id>&accesskey=<chave>&fmt=lrc` (`content` em base64).
- Cada pedido com `.timeout(Duration::from_secs(3))`.

- [ ] **Step 1: testes que falham** (JSON inventado, letra inventada "linha de teste"): `escolhe_pela_duracao` (233 s contra 263 e
  231 → o de 231; sem a nossa → o primeiro; todos a mais de 8 s → `None`), `netease_le_a_busca_e_a_letra`, `qq_le_a_letra`,
  `kugou_decodifica_o_base64`, `lrc_vazio_nao_conta` (um LRC só com etiquetas `[ar:]` dá `None`).
- [ ] **Step 2:** `cargo test -p letras asiaticas` → falha.
- [ ] **Step 3:** implementar; `em_cadeia` chama as três.
- [ ] **Step 4:** testes passam; ao vivo, `cargo run -p letras --example buscar_letra -- "<título>" "<artista>" "<álbum>" <s>`
  com uma música asiática conhecida acha pelas três (o exemplo ganha um argumento opcional `--fonte <chave>` para perguntar a
  uma só e imprimir só a nota e o número de linhas, nunca o texto).
- [ ] **Step 5:** commit `feat(letras): NetEase, QQ e KuGou`.

### Task 3: AMLL TTML DB

**Files:** Modify `app/crates/letras/src/fontes.rs`, `app/crates/letras/src/lrclib.rs` (`Pedido.spotify_id`)

**Interfaces:**
- Produces: `Pedido.spotify_id: Option<String>` (base62); `pub(crate) fn endereco_da_amll(pasta: &str, id: &str) -> String` =
  `https://raw.githubusercontent.com/amll-dev/amll-ttml-db/refs/heads/main/<pasta>/<id>.ttml`; `Cliente::amll(&self, p) ->
  Resultado<Option<Achada>>`: tenta `spotify-lyrics/<spotify_id>` e, sem ele ou sem achar, `ncm-lyrics/<netease_id>` (de
  `netease_id`). 404 é "não tem". O TTML vai por `ttml_para_lrc`.
- [ ] **Step 1: teste** `endereco_da_amll_spotify_e_netease` (os dois endereços exatos).
- [ ] **Step 2:** falha. **Step 3:** implementar. **Step 4:** passa; `buscar_letra --fonte amll` com uma faixa conhecida.
- [ ] **Step 5:** commit `feat(letras): AMLL TTML DB pelo id do Spotify ou do NetEase`.

### Task 4: Genius (texto e significados)

**Files:** Create `app/crates/letras/src/genius.rs`; Modify `fontes.rs`, `lib.rs`

**Interfaces:**
- Produces:
  - `pub struct Significado { pub trecho: String, pub texto: String }`.
  - `Cliente::genius(&self, p) -> Resultado<Option<Achada>>` (só `simples`) e `Cliente::significados(&self, p) ->
    Resultado<Vec<Significado>>`.
  - Puras: `musica_do_genius(json_da_busca, p) -> Option<(u64, String)>` (id e endereço da página; o primeiro resultado com
    título e artista que batem pelo `normalizar`), `texto_da_pagina(html) -> Option<String>` (os `div` com
    `data-lyrics-container="true"`, `<br>` vira quebra, sem tags e com as entidades HTML resolvidas),
    `significados_de(json) -> Vec<Significado>` (cada `referent`: `fragment` e o `body.plain` da primeira anotação).
- Endereços: `https://genius.com/api/search/song?q=<título artista>` (`response.sections[0].hits[].result`: `id`, `title`,
  `primary_artist.name`, `url`), a página da música (o `url`) e `https://genius.com/api/referents?song_id=<id>&text_format=plain&
  per_page=50`. Conferir ao vivo na implementação; se a API pedir chave, o Genius sai da parte (anotar no AGENTS.md).
- [ ] **Step 1: testes** com HTML e JSON inventados: `acha_a_musica_certa` (o segundo resultado é o que bate),
  `tira_o_texto_da_pagina` (duas caixas, `<br/>`, `&#x27;`, um link dentro), `le_os_significados`.
- [ ] **Step 2:** falha. **Step 3:** implementar. **Step 4:** passa; `buscar_letra --fonte genius` mostra só a nota e quantos
  significados vieram.
- [ ] **Step 5:** commit `feat(letras): Genius, o texto e os significados`.

### Task 5: limite de 3 s e o descanso depois de um 429

**Files:** Modify `app/crates/letras/src/fontes.rs`, `lrclib.rs`

**Interfaces:**
- Produces: `pub(crate) fn espera_do_429(retry_after: Option<&str>) -> Duration` (segundos inteiros; ausente ou ilegível → 60 s;
  teto 3600 s); `Cliente` guarda `descanso: Mutex<HashMap<Fonte, Instant>>`; `fn ler(...)` passa a receber a `Fonte` e, num 429,
  marca o descanso e devolve `Err(Rede("<fonte> pediu um tempo"))`; perguntar a uma fonte em descanso devolve esse erro sem rede.
  Better Lyrics e Unison ganham `.timeout(3 s)` (o LRCLIB mantém o de hoje, porque é a reserva das outras).
- [ ] **Step 1: teste** `espera_do_429_tem_piso_e_teto` ("120" → 120 s; None → 60; "abc" → 60; "99999" → 3600).
- [ ] **Step 2–4:** falha, implementar, passa.
- [ ] **Step 5:** commit `feat(letras): 3 s por fonte e descanso depois de um 429`.

### Task 6: o pedido `letra` no protocolo

**Files:** Modify `app/crates/provedores/src/protocolo.rs`, `cliente.rs`, `lib.rs`, `src/bin/provedor-exemplo.rs`,
`tests/conversa.rs`; `docs/f1-provedores.md`

**Interfaces:**
- Produces:
  - `CorpoDoPedido::Letra { faixa: String, #[serde(default)] legendas: bool, #[serde(default)] idioma: Option<String> }`
    (no fio `"pedido":"letra"`).
  - `CorpoDaResposta::Letra { formato: FormatoDaLetra, conteudo: String, #[serde(default)] idioma: Option<String>,
    #[serde(default)] legendas: Vec<Legenda> }`, `pub enum FormatoDaLetra { Lrc, Ttml, Texto }` (minúsculas no fio, um
    desconhecido vira `Texto`), `pub struct Legenda { pub idioma: String, pub nome: String }`.
  - "Não tem" é `CorpoDaResposta::erro_com(Causa::NaoAchou, ...)` (a causa que já existe para "não achei"; conferir o nome em
    `protocolo.rs`).
  - `Cliente::letra(&self, faixa: &str, legendas: bool, idioma: Option<&str>, prazo: Duration) ->
    Resultado<Option<(FormatoDaLetra, String, Option<String>, Vec<Legenda>)>>` (`Ok(None)` para "não tem").
  - O exemplo declara `Capacidade::Letra` e responde a faixa `"1"` com um LRC inventado de 2 linhas; as outras, "não tem".
- [ ] **Step 1: testes** em `protocolo.rs`: `letra_vai_e_volta` (pedido e resposta em JSON; formato desconhecido vira texto); em
  `tests/conversa.rs`: `o_exemplo_responde_a_letra` (faixa 1 → LRC; faixa 9 → `Ok(None)`).
- [ ] **Step 2–4:** falha, implementar, passa (`cargo test -p provedores`; se o exe de teste for bloqueado pelo 4551, mudar um
  texto do exemplo, como já fizemos).
- [ ] **Step 5:** `docs/f1-provedores.md` ganha a linha do pedido `letra`. Commit `feat(provedores): pedido letra no protocolo`.

### Task 7: a letra do Spotify e a do YouTube Music (e as legendas) nos provedores

**Files:**
- Modify: `app/provedores/spotify/src/{conversao.rs,dados.rs,spotify.rs,main.rs}`
- Modify: `app/provedores/youtube-music/src/{conversao.rs,main.rs}`

**Interfaces:**
- Consumes: Task 6.
- Produces:
  - Spotify: `conversao::letra_do_spotify(json: &serde_json::Value) -> Option<(FormatoDaLetra, String)>`: `syncType ==
    "LINE_SYNCED"` → LRC (`[mm:ss.cc]` de `startTimeMs`; linha vazia ou "♪" sai; com `syllables`, as palavras com `<mm:ss.cc>`);
    senão texto. `Consultas::letra(&self, id: &str, ate: Instant) -> Result<Option<(FormatoDaLetra, String)>, Falha>`
    (padrão "não tem"); `PelaSessao::letra`: a capa do álbum pelo `librespot-metadata` (`Track::get` → `album.covers`) e
    `spclient().request_as_json(GET, "/color-lyrics/v2/track/<id>/image/spotify:image:<capa>?format=json&vocalRemoval=false&
    market=from_token")` (sem capa, sem o pedaço `/image/...`), como o Spotifast; `NotFound` é "não tem". Capacidade `Letra`.
  - YouTube Music: `legendas: false` → `music_details(id)` → `lyrics_id` → `music_lyrics` → texto; `legendas: true` →
    `player(id)` → as legendas que não são automáticas; a do `idioma` pedido, senão a primeira; o endereço com `&fmt=json3`
    lido e passado por `conversao::lrc_das_legendas(json3: &serde_json::Value) -> Option<String>` (cada `event` com `tStartMs` e o
    texto dos `segs` juntos; evento vazio sai); a resposta leva `legendas` com todas as não automáticas (`idioma`, `nome`).
    Capacidade `Letra`.
- [ ] **Step 1: testes** com JSON inventado: `spotify_por_linha_vira_lrc`, `spotify_sem_tempo_vira_texto`,
  `spotify_silabas_viram_palavras`, `legendas_viram_lrc` (com um evento vazio e um com dois `segs`).
- [ ] **Step 2–4:** falha, implementar, passa (`cargo test -p provedor-spotify -p provedor-youtube-music`).
- [ ] **Step 5:** ao vivo: `provedor-youtube-music --teste` (ou um exemplo pequeno) pedindo a letra de uma faixa conhecida, e o
  Spotify com a conta do teste da F6 (`dados-f6`) imprimindo só o formato e o número de linhas. Commit
  `feat(provedores): letra do Spotify, do YouTube Music e as legendas`.

### Task 8: a cadeia no Player, com as perguntas aos provedores e a escolha guardada

**Files:**
- Modify: `app/player/src/letrista.rs`, `app/player/src/app/letra.rs`, `app/player/src/remoto.rs`
- Modify: `app/crates/historico/src/lib.rs` (tabela `escolhas_de_letra`)

**Interfaces:**
- Consumes: Tasks 1, 6, 7.
- Produces:
  - `remoto.rs`: `Tarefa::Letra { id: String, legendas: bool, idioma: Option<String>, devolver: SyncSender<Resultado<
    Option<Achada>>> }` (o trabalhador chama `Cliente::letra` com prazo de 3 s e converte por `letras::achada_do_formato`, com
    `fonte` posta); `Remoto::pergunta_de_letra(&self, fonte: Fonte, servico: &str, id: &str, idioma: Option<String>) ->
    Option<letrista::Pergunta>`, onde `pub type Pergunta = Box<dyn FnOnce() -> Resultado<Option<Achada>> + Send>` (manda a
    tarefa e espera 3 s; sem trabalhador, `None`).
  - `app/letra.rs`: `pub(crate) fn fontes_do_provedor(servico: &str, id: &str, par: Option<(&str, &str)>) -> Vec<(Fonte, String,
    String)>` (pura: Spotify só com `servico == "spotify"`; YouTube Music e Legendas com `servico == "youtube-music"` ou par
    `youtube-music`); `Pedido.spotify_id` posto para faixas do Spotify.
  - `letrista.rs`: `Recado::Buscar(chave, Pedido, Perguntas)` com `pub type Perguntas = Vec<(Fonte, Pergunta)>`;
    `Recado::Escolher { chave: String, fonte: Option<Fonte>, idioma: Option<String>, pedido: Pedido, pergunta: Option<Pergunta> }`
    (`None` = Automático; `idioma` só para as legendas);
    `Resposta` ganha `fontes: Vec<(Fonte, EstadoDaFonte)>` e `escolhida: bool`; `pub enum EstadoDaFonte { Mostrando, Achou {
    nota: u8, linhas: usize }, NaoAchou, ForaDoAr, NaoPerguntada }` (todas as ligadas aparecem, na ordem dos ajustes); a thread
    guarda as achadas da chave de agora para trocar sem rede; `Letrista::escolher(...)`.
  - `historico`: `escolha_da_letra(&self, chave) -> Resultado<Option<String>>`, `guardar_escolha_da_letra(&self, chave,
    fonte: Option<&str>)` (`None` apaga).
  - Uma letra guardada sem fonte nova continua lida como hoje; `nome_da_fonte` cobre as 11 chaves e `manual`.
  - As legendas do YouTube de uma faixa de outro serviço só valem com a duração da gravação casada a ±3 s da faixa (o `par`
    traz a duração; sem ela, ficam de fora).
- [ ] **Step 1: testes que falham:** `fontes_do_provedor_por_servico` (local → vazio; spotify → [Spotify]; youtube-music →
  [YoutubeMusic, Legendas]; spotify com par do YouTube Music → as três), `estado_das_fontes_na_ordem` (ligadas em ordem, as não
  perguntadas como `NaoPerguntada`, a mostrada como `Mostrando`), `a_escolha_e_da_chave` (escolher na chave A com a resposta da
  chave B à vista não muda B), `escolha_guardada` no `historico` (guardar, ler, apagar).
- [ ] **Step 2–4:** falha, implementar, passa.
- [ ] **Step 5:** commit `feat(player): a cadeia com as fontes dos provedores e a escolha da fonte`.

### Task 9: o menu "Escolher outra fonte"

**Files:** Modify `app/player/src/menu.rs`, `app/player/src/app/menu.rs`, `app/player/src/ui/painel/letra.rs` (ou onde o
rodapé da fonte é desenhado hoje), `app/player/src/ui/faixa.rs`, `app/player/src/ui/letra_cheia.rs`

**Interfaces:**
- Consumes: Task 8 (`Resposta.fontes`, `escolhida`, `Letrista::escolher`).
- Produces: `Alvo::FonteDaLetra`, `Acao::EscolherFonte(Option<Fonte>)`, `Acao::EscolherLegenda(String)` (cada idioma das
  legendas já perguntadas vira uma entrada "Legendas do YouTube: <nome>", no lugar da entrada única); `menu::entradas` para esse alvo: "Automático" primeiro
  (marcado quando `!escolhida`), depois uma por fonte com o rótulo `"<nome>: <estado>"`, estados "mostrando", "palavra por palavra,
  N linhas", "por linha, N linhas", "só o texto, N linhas", "não achou", "fora do ar", "ainda não perguntada". O rodapé da fonte
  (hoje um texto) vira um botão que abre esse menu, nos três lugares. Escolher manda `Letrista::escolher` com a pergunta do
  provedor quando a fonte é dele.
- [ ] **Step 1: teste** `menu_das_fontes` em `menu.rs` (a ordem, o rótulo de cada estado, "Automático" marcado, as legendas em
  dois idiomas virando duas entradas).
- [ ] **Step 2–4:** falha, implementar, passa.
- [ ] **Step 5:** commit `feat(player): escolher outra fonte da letra`.

### Task 10: os significados do Genius na página Letra

**Files:** Modify `app/player/src/letrista.rs`, `app/player/src/ui/faixa.rs`; Create `app/player/src/significados.rs`

**Interfaces:**
- Consumes: Task 4 (`Cliente::significados`, `Significado`).
- Produces: `Recado::Significados(chave, Pedido)`, `Letrista::significados(&self) -> (String, Arc<Vec<Significado>>)` (a
  chave e a lista; pedidos só com a aba Letra da faixa aberta e o botão ligado, uma vez por chave); `significados::anotar(linhas:
  &[Linha], s: &[Significado]) -> Vec<Vec<usize>>` (pura: para cada significado, as linhas cujo texto normalizado contém um
  pedaço do trecho normalizado de pelo menos 12 letras; sem nenhuma, ele vai para o fim). Na aba Letra, o botão "Significados"
  (só quando há algum) mostra cada um embaixo da última linha que ele anota, em letra de apoio e recuado.
- [ ] **Step 1: teste** `anotar_casa_os_trechos` (um trecho de duas linhas, um que não casa, maiúsculas e acentos diferentes).
- [ ] **Step 2–4:** falha, implementar, passa.
- [ ] **Step 5:** commit `feat(player): significados do Genius na página Letra`.

### Task 11: conferir, release e documentos

- [ ] `cargo fmt --all`, `cargo clippy --workspace --all-targets` (zero avisos), `cargo test --workspace --no-fail-fast`.
- [ ] Cópia muda (`dados-f6`, com o Spotify e o YouTube Music): uma faixa do Spotify com a letra do Spotify (rodapé
  "Spotify"), o menu de fontes com os estados, escolher LRCLIB e voltar a Automático, reabrir a cópia e a escolha continuar, os
  significados de uma faixa conhecida, uma música do computador (WAV de teste) sem atraso. Fotos por `PrintWindow`.
- [ ] Release: renomear os exes abertos e `cargo build --release -p player -p provedor-spotify -p provedor-youtube-music
  -p provedor-soundcloud -p provedor-radios -p provedor-podcasts`; abrir a release numa cópia e fechar.
- [ ] `app/README.md` (as fontes, o menu, os significados), `docs/f4-letras.md` (a parte 1 da fase 4), AGENTS.md seções 3 (o
  número de testes), 4 (o crate `letras`) e 7/8. `THIRD-PARTY-NOTICES.md` não muda (nada copiado; os endereços seguem o limusic
  e o Spotifast, citados nos comentários).
