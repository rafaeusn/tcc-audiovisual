# Fase 4, parte 4: o editor de sincronia e o envio ao LRCLIB — plano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** corrigir o texto e os tempos da letra da música que o Player toca (escrevendo, ou batendo no ritmo), guardar como
"Sua edição" e, por um botão com confirmação, enviar a letra ao LRCLIB.

**Architecture:** a lógica do editor é pura (`player/src/editor_da_letra.rs`): as linhas com tempo opcional, o cursor, as
operações de texto, as marcas do ritmo, o laço e o resultado. A edição é guardada no `historico` e entra na thread das letras
como a fonte "Sua edição". O envio (desafio, prova de trabalho, publicação) fica no crate `letras`, como o LRCGET
(`src-tauri/src/lrclib/challenge_solver.rs`, `publish.rs`, MIT).

**Tech Stack:** Rust 2024, GPUI 0.2.2, `ureq` 2, `sha2` 0.10 (já no `Cargo.lock`, MIT/Apache), SQLite (`historico`).

**Spec:** [`docs/superpowers/specs/2026-11-29-fase4-letras3-design.md`](../specs/2026-11-29-fase4-letras3-design.md), parte 4.

## Global Constraints

- Só para a música que o Player toca (local ou de serviço); com outro app, o botão explica: "Para editar, toque a música pelo
  Player".
- Nada vai ao LRCLIB sem o clique em "Enviar ao LRCLIB" **e** a confirmação. Só com título, artista, álbum e duração conhecidos.
- O LRCLIB recebe `{trackName, artistName, albumName, duration, plainLyrics, syncedLyrics}` (duração arredondada ao segundo),
  com `X-Publish-Token: <prefix>:<nonce>`; o `syncedLyrics` vai por linha (sem os tempos das palavras); 201 é sucesso.
- O desafio é resolvido numa thread: SHA-256 de `prefix + nonce` (o nonce em decimal), aceito quando os bytes do hash, lidos
  em ordem, não passam dos do alvo (como o `verify_nonce` do LRCGET).
- A edição guardada vence as outras fontes até a pessoa escolher outra fonte ou "Automático"; ela continua no menu de fontes
  para voltar. Guardar uma edição zera o acerto de sincronia da música (os tempos novos já são os certos).
- Nenhuma letra de verdade nos testes. Textos curtos, sem caixa alta; medidas por `ui/medidas.rs`.
- `cargo fmt`, clippy sem aviso, testes; cópia muda conferida; release no fim.

## Review Focus

1. Uma música sem letra nenhuma: o editor abre vazio, "Colar a letra" traz o texto, o ritmo dá os tempos e guardar funciona.
2. Editar o texto de uma linha que tinha tempos por palavra: os tempos das palavras dela saem (as palavras mudaram), o da linha
   fica.
3. Tempos fora de ordem ou linhas sem tempo numa letra com tempos: guardar e enviar avisam quais linhas, sem gravar nada
   quebrado.
4. Trocar de música ou parar com o editor aberto: o editor fecha sem guardar (com aviso), e o laço não pula a música nova.
5. A prova de trabalho que demora ou a rede que cai: o botão mostra "Enviando...", não trava a tela, e o erro diz o motivo.

---

### Task 1: o LRC escrito e o envio ao LRCLIB (crate `letras`)

**Files:** Modify `app/crates/letras/src/lrc.rs`, `app/crates/letras/src/lrclib.rs`, `app/crates/letras/Cargo.toml`

**Interfaces:**
- Produces:
  - `pub fn escrever_lrc(linhas: &[Linha], com_palavras: bool) -> String`: `[mm:ss.cc]texto`, e `<mm:ss.cc>` antes de cada
    palavra marcada quando `com_palavras`. `pub fn texto_simples(linhas: &[Linha]) -> String` (as linhas sem tempos, por `\n`).
  - `pub fn resolver_desafio(prefixo: &str, alvo_hex: &str) -> Option<u64>` (`None` com alvo inválido).
  - `pub struct Publicacao { pub titulo, pub artista, pub album: String, pub duracao_s: f64, pub simples: String,
    pub sincronizada: Option<String> }` e `Cliente::publicar(&self, p: &Publicacao) -> Resultado<()>`: `POST
    https://lrclib.net/api/request-challenge` → resolver → `POST /api/publish`. Um status que não é 201 vira erro com o
    status e a mensagem do corpo (`message`).
- [ ] **Testes**: `lrc_escrito_volta_igual` (ler_lrc(escrever_lrc(x, true)) dá os mesmos textos, tempos a 0,01 s e as
  palavras), `lrc_por_linha_sem_palavras`, `texto_simples_sem_tempos`, `resolve_um_desafio_facil` (alvo `"0F" + "FF"*31`:
  o SHA-256 de `prefixo + nonce` começa com byte ≤ 0x0F), `alvo_invalido_nao_resolve`, `publicacao_no_formato_do_lrclib`
  (o JSON tem `trackName`, `artistName`, `albumName`, `duration` arredondada, `plainLyrics`, `syncedLyrics`).
- [ ] Falha, implementar, passa (`cargo test -p letras`).

### Task 2: guardar a edição (crate `historico`)

**Files:** Modify `app/crates/historico/src/lib.rs`

**Interfaces:**
- Produces: tabela `letras_editadas (chave TEXT PRIMARY KEY, lrc TEXT NOT NULL, sincronizada INTEGER NOT NULL, editada_em
  INTEGER NOT NULL)`; `pub fn letra_editada(&self, chave: &str) -> Resultado<Option<(String, bool)>>`, `pub fn
  guardar_letra_editada(&self, chave: &str, lrc: &str, sincronizada: bool) -> Resultado<()>`.
- [ ] **Teste** `guarda_e_le_a_edicao` (guardar, ler, guardar de novo troca; outra chave não tem).
- [ ] Falha, implementar, passa.

### Task 3: o editor (só a lógica)

**Files:** Create `app/player/src/editor_da_letra.rs`

**Interfaces:**
- Produces:
  - `pub struct LinhaEditada { pub t: Option<f64>, pub texto: String, pub palavras: Vec<Option<f64>> }` (um tempo por palavra
    separada por espaço; vazio = sem tempos de palavra).
  - `pub enum Modo { Texto, Ritmo }`; `pub struct Editor { pub chave: String, pub linhas: Vec<LinhaEditada>, pub atual: usize,
    pub cursor: usize /* bytes na linha atual */, pub marcado: Option<Range<usize>>, pub modo: Modo, pub por_palavra: bool,
    pub atraso_do_toque: f64, pub mudou: bool }` (e a pilha das marcas, privada, para desfazer).
  - `Editor::da_letra(chave, &[letras::Linha], sincronizada: bool) -> Self`; `colar(&mut self, texto: &str)` (troca tudo; LRC
    com tempos é lido com os tempos, texto puro vira linhas sem tempo).
  - Texto: `escrever(&mut self, novo: &str, marcar: bool)` (no cursor, ou no lugar do marcado — a tecla morta), `apagar(&mut
    self)` (Backspace; no começo da linha junta com a de cima), `apagar_a_frente(&mut self)`, `quebrar(&mut self)` (Enter: a
    linha nova fica com o resto e sem tempo), `mover(&mut self, Direcao)` (`Esquerda`, `Direita`, `Cima`, `Baixo`, `Inicio`,
    `Fim`), `ir_para_linha(&mut self, i)`. Mudar o texto de uma linha apaga os tempos das palavras dela.
  - Ritmo: `marcar(&mut self, agora: f64)` (o tempo é `agora - atraso_do_toque`; por linha, marca a linha e vai à próxima;
    por palavra, a primeira marca é a linha e a palavra 0, e a última palavra marcada passa à próxima linha), `desfazer(&mut
    self)`, `aceitar(&mut self)` (vai à próxima linha), `deslocar(&mut self, s: f64)` (a linha e as palavras dela), `laco(&self)
    -> Option<(f64, f64)>` (de 1 s antes do começo da linha até o começo da seguinte, só com os dois conhecidos).
  - `resultado(&self) -> Result<Vec<letras::Linha>, String>` e `sincronizada(&self) -> bool`: sem nenhum tempo, letra de
    texto; com tempos, toda linha com texto precisa do dela ("Faltam os tempos das linhas 3 e 7") e os tempos não podem voltar
    ("A linha 5 começa antes da 4"); `lrc(&self) -> Result<String, String>`.
- [ ] **Testes**: `abre_a_letra_e_volta_igual`, `colar_texto_e_lrc`, `escrever_no_meio_e_tecla_morta`, `quebrar_e_juntar`,
  `editar_tira_os_tempos_das_palavras`, `marcar_por_linha_com_atraso_do_toque`, `marcar_por_palavra_passa_de_linha`,
  `desfazer_e_deslocar`, `laco_da_linha`, `resultado_avisa_falta_e_ordem`, `sem_tempos_vira_texto`.
- [ ] Falha, implementar, passa (`cargo test -p player editor_da_letra`).

### Task 4: "Sua edição" na thread das letras e no menu

**Files:** Modify `app/player/src/letrista.rs`, `app/player/src/app/letra.rs`, `app/player/src/menu.rs`,
`app/player/src/app/menu.rs`

**Interfaces:**
- Consumes: Task 2.
- Produces: `Recado::GuardarEdicao { chave, lrc, sincronizada }` (guarda em `letras_editadas`, põe a letra em `letras` com a
  fonte `"edicao"`, escolha `"edicao"`, zera o acerto, responde) e `Recado::UsarEdicao(chave)`; `Letrista::guardar_edicao`,
  `usar_edicao`; `nome_da_fonte("edicao")` = "Sua edição"; `Resposta.tem_edicao: bool`. No menu de fontes: "Sua edição"
  (marcada quando mostrada) quando há edição, e "Editar letra" (`Acao::EditarLetra`).
- [ ] **Testes**: na `letrista`, `edicao_vence_e_volta` (guardar responde "Sua edição"; Automático troca; `UsarEdicao` volta),
  com banco em memória como os testes de hoje; no `menu`, `menu_de_fontes_com_edicao`.
- [ ] Falha, implementar, passa.

### Task 5: o editor na tela

**Files:** Modify `app/player/src/app.rs`, `app/player/src/app/letra.rs`, `app/player/src/ui/faixa.rs`,
`app/player/src/ui/campo.rs`, `app/player/src/main.rs`; Create `app/player/src/ui/editor_da_letra.rs`

**Interfaces:**
- Consumes: Tasks 3 e 4.
- Produces:
  - `Player.editor: Option<Editor>`; `abrir_editor_da_letra()` (pelo "Editar letra" da aba Letra da faixa e do menu de fontes;
    abre a página da faixa na aba Letra; recusa com aviso se a música não é do Player), `fechar_editor()`,
    `guardar_edicao()` ("Letra guardada" e fecha). Trocar de música ou parar fecha o editor ("A edição foi descartada: a
    música mudou").
  - Na aba Letra da faixa, com o editor aberto: no alto, Texto | Ritmo, "Por palavra" (no ritmo), "Colar a letra", "Atraso do
    toque − 0,00 s +", e Cancelar, Guardar e "Enviar ao LRCLIB"; embaixo, a lista das linhas (o tempo `0:12,50` ou "—" e o
    texto; a atual destacada; clicar escolhe a linha). No Texto, a linha atual mostra o cursor no meio do texto (o texto antes e
    depois dele) e recebe as letras pelo caminho do sistema (`receber_texto`; os métodos do `EntityInputHandler` mandam ao
    editor quando ele está no Texto). No Ritmo, a frase de ajuda: "Espaço marca, Enter passa à próxima, Backspace desfaz, ← →
    acertam a linha".
  - Teclado (`ao_teclar`, antes dos campos): Texto: ← → ↑ ↓ Home End, Backspace, Delete, Enter, Esc fecha; Ritmo: espaço,
    Enter, Backspace, ← → (0,05 s; Shift, 0,5 s), Esc volta ao Texto.
  - O laço, a cada quadro, no Ritmo: passou do fim, `local.ir(começo)`; ao entrar no Ritmo e ao passar de linha, a música vai a
    1 s antes da linha (se ela tem tempo).
- [ ] Implementar; `cargo build -p player`.

### Task 6: enviar ao LRCLIB

**Files:** Modify `app/player/src/app/letra.rs`, `app/player/src/ui/editor_da_letra.rs`

**Interfaces:**
- Consumes: Tasks 1 e 5.
- Produces: `Player.envio: Option<EstadoDoEnvio>` (`Confirmar(Publicacao)`, `Enviando`); "Enviar ao LRCLIB" guarda a edição,
  monta a `Publicacao` (título, artista, álbum, a duração da faixa, o texto e o LRC por linha) e abre a confirmação: uma
  janela por cima com os quatro dados, "N linhas, com os tempos" (ou "só o texto"), "A letra fica pública no LRCLIB, para
  qualquer app." e Cancelar | Enviar. Enviar: a publicação numa thread (`background_spawn`), "Enviando..." no botão; no fim,
  "Enviada ao LRCLIB" ou "O LRCLIB recusou: <motivo>". Sem álbum ou duração, o botão fica apagado com a dica do que falta.
- [ ] Implementar; `cargo build -p player`.

### Task 7: conferir, release e documentos

- [ ] `cargo fmt --all`, clippy sem aviso, `cargo test --workspace`, `cargo deny check licenses sources`.
- [ ] Cópia muda com a música inventada da parte 3: abrir o editor, mudar uma palavra no meio de uma linha, quebrar e juntar,
  colar uma letra inventada numa música sem letra, bater no ritmo (o laço e as marcas), guardar ("Sua edição" no rodapé e no
  menu), Automático e voltar, e "Enviar ao LRCLIB" **até a confirmação** (sem enviar).
- [ ] Release, `app/README.md`, `docs/f4-letras.md`, AGENTS.md (seções 4, 7 e 8; a fase 4 completa).
