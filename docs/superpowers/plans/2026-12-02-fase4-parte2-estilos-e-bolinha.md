# Fase 4, parte 2: estilos e a bolinha na tela cheia — plano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a letra em tela cheia ganha seis estilos e um tamanho escolhidos nas Configurações (com uma prévia que anda), a bolinha
que pula de palavra em palavra (e de uma linha à próxima nas pausas) e a rolagem para ler para trás.

**Architecture:** três partes puras e testadas — a aparência de cada estilo (`letra_estilo.rs`), a posição da bolinha a cada
instante (`bolinha.rs`) e a rolagem para trás (`Rolagem`) — e a tela cheia (`ui/letra_cheia.rs`) que as aplica. As posições das
palavras saem do GPUI (`window.text_system().shape_text` e `position_for_index`) dentro de um `canvas` por cima da linha cantada,
que desenha a bolinha. A prévia das Configurações usa a mesma função de desenho com três linhas inventadas e um relógio em laço.

**Tech Stack:** Rust 2024, GPUI 0.2.2.

**Spec:** [`docs/superpowers/specs/2026-11-29-fase4-letras3-design.md`](../specs/2026-11-29-fase4-letras3-design.md), parte 2.

## Global Constraints

- Medidas de `ui/medidas.rs`; texto com "…" por `ui::linha`; nomes, comentários e textos em português; sem " · ".
- O GPUI 0.2 não desfoca texto: a distância vira opacidade e tamanho.
- Fontes: só as que o app já tem (Instrument Sans em 4 pesos e a Instrument Sans Titulo, condensada e pesada). Nenhuma fonte nova
  é baixada.
- "Efeitos de animação" do Windows desligado (`Player::movimento_reduzido`) ou modo seguro: a bolinha não pula (fica na palavra
  cantada) e a letra não desliza.
- Ajustes novos com `#[serde(default)]` e correção em `validar()`.
- `cargo fmt --all`, `cargo clippy --workspace --all-targets` sem aviso, `cargo test --workspace`; a release atualizada no fim.
- Nenhuma letra de verdade nos testes nem na prévia (linhas inventadas).

## Review Focus

1. Letra só por linha (sem tempos de palavra) ou só texto: sem bolinha, sem erro.
2. Linha que quebra em duas na tela: a bolinha segue a palavra na segunda linha (a posição vem do texto quebrado na largura certa).
3. Pausa curta entre duas linhas (menos que um pulo): a bolinha espera a linha seguinte, sem atravessar a tela correndo.
4. Mudar o tamanho da letra ou da janela no meio: a bolinha continua em cima da palavra (as posições são medidas a cada quadro).
5. Rolar para trás e soltar: depois de 4 s a letra volta à linha cantada; uma faixa nova volta na hora.

---

### Task 1: os ajustes de estilo, tamanho e bolinha

**Files:** Modify `app/crates/nucleo/src/ajustes.rs`

**Interfaces:**
- Produces: `pub enum EstiloDaLetra { Destaque, Brilho, Foco, Simples, Cartaz, Calma }` (`#[default] Destaque`, serde
  kebab-case, `TODOS: [Self; 6]`, `nome(self) -> &'static str` com "Destaque", "Brilho", "Foco", "Simples", "Cartaz",
  "Calma"); em `Ajustes`: `letra_estilo: EstiloDaLetra`, `letra_tamanho: u16` (padrão 100), `letra_bolinha: bool` (padrão
  `true`). `validar()` põe `letra_tamanho` no múltiplo de 10 mais perto, entre 60 e 180.
- [ ] **Step 1: teste** `tamanho_da_letra_fica_entre_60_e_180`: 55 → 60, 200 → 180, 104 → 100, 106 → 110; e um `ajustes.toml`
  sem os campos novos lê com Destaque, 100 e bolinha ligada; `"cartaz"` lê como `Cartaz`.
- [ ] **Step 2–4:** falha, implementar, passa (`cargo test -p nucleo`).

### Task 2: a aparência de cada estilo

**Files:** Create `app/player/src/letra_estilo.rs`; Modify `app/player/src/main.rs` (`mod`)

**Interfaces:**
- Consumes: `nucleo::EstiloDaLetra`.
- Produces: `pub struct Aparencia { pub familia: &'static str, pub peso: u16, pub escala: f32, pub encolhe: f32, pub queda: f32,
  pub piso: f32, pub brilho: bool }` e `pub fn aparencia(e: EstiloDaLetra) -> Aparencia`; `Aparencia::alfa(&self, longe: f32) ->
  f32` (1 na linha cantada; cai `queda` por linha, até `piso`, e 0 depois de 5 linhas) e `Aparencia::tamanho(&self, base: f32,
  longe: f32) -> f32` (`base * escala`, menos `encolhe` por linha até 2 linhas).
- Valores (decisão do plano, a conferir na tela): Destaque (Instrument Sans, 700, escala 1,25, encolhe 0,08, queda 0,45, piso
  0,12); Brilho (Instrument Sans, 600, 1,1, 0,06, 0,4, 0,15, brilho); Foco (Instrument Sans, 700, 1,0, 0,14, 0,3, 0,1); Simples
  (Instrument Sans, 600, 0,95, 0, 0,22, 0,3); Cartaz (Instrument Sans Titulo, 400, 1,45, 0,1, 0,5, 0,1); Calma (Instrument Sans,
  500, 0,8, 0,03, 0,12, 0,45).
- [ ] **Step 1: teste** `cada_estilo_tem_a_sua_cara`: as seis aparências são diferentes; Cartaz usa `FONTE_TITULO`; Simples não
  encolhe (`tamanho(40.0, 2.0) == tamanho(40.0, 0.0)`); `alfa(0.0) == 1.0` em todos; Calma em 3 linhas mais visível que
  Destaque; `alfa(6.0) == 0.0`; só Brilho tem brilho.
- [ ] **Step 2–4:** falha, implementar, passa.

### Task 3: a bolinha

**Files:** Create `app/player/src/bolinha.rs`

**Interfaces:**
- Produces: `pub struct Palavra { pub t: f64, pub x: f32, pub y: f32, pub largura: f32 }` (o começo da palavra cantada, o
  centro dela na horizontal e o topo das letras, em pixels da caixa da linha cantada); `pub struct Bolinha { pub x: f32, pub y:
  f32, pub achatado: f32, pub anel: Option<(f32, f32)> }` (centro, achatamento de 0 a 1, raio e opacidade do anel);
  `pub fn posicao(palavras: &[Palavra], seguinte: Option<&Palavra>, t: f64, reduzido: bool) -> Option<Bolinha>`.
- Regras (constantes no arquivo): `RAIO` 6 px acima do topo da palavra; pulo de `PULO_S` = 0,35 s no máximo (ou 60% do intervalo
  entre as duas palavras, o que for menor), arco de 18 px + 15% da distância; achata nos últimos 12% do pulo e nos primeiros
  0,08 s depois de pousar (até 0,35); o anel nasce ao pousar e dura 0,35 s (raio de 0 a 60% da largura da palavra, opacidade de
  0,6 a 0); entre linhas, pula para a `seguinte` (a primeira palavra da próxima linha, já na posição em que ela vai ficar) só se a
  pausa for de pelo menos `PAUSA_MINIMA_S` = 0,25 s, senão espera nela; antes da primeira palavra começar, `None`; `reduzido`:
  parada na palavra cantada, sem achatar nem anel.
- [ ] **Step 1: testes**: `espera_na_palavra` (entre o começo de uma palavra e o pulo, x e y dela), `no_meio_do_pulo_fica_acima`
  (y menor que o topo das duas e x entre elas), `pousa_na_hora` (em `t` da palavra seguinte, x dela), `anel_depois_de_pousar` (aos
  0,1 s, anel com raio > 0; aos 0,5 s, sem anel), `pula_para_a_linha_seguinte_so_com_pausa` (pausa de 1 s: no meio do pulo, x entre
  a última e a `seguinte`; pausa de 0,1 s: fica na última), `parada_com_movimento_reduzido`, `nada_antes_da_primeira`.
- [ ] **Step 2–4:** falha, implementar, passa.

### Task 4: a tela cheia com os estilos, o tamanho, a bolinha e a rolagem

**Files:** Modify `app/player/src/ui/letra_cheia.rs`, `app/player/src/app.rs` (o estado da rolagem); Create
`app/player/src/rolagem_da_letra.rs`

**Interfaces:**
- Consumes: Tasks 1 a 3.
- Produces:
  - `rolagem_da_letra.rs`: `pub struct Rolagem { pub deslocamento: f32, pub desde: Option<Instant> }` com `rolar(&mut self,
    linhas: f32, agora: Instant)`, `alvo(&self, cantada: f32, agora: Instant) -> f32` (a cantada mais o deslocamento enquanto não
    passaram `VOLTA_S` = 4 s do último rolar; depois, a cantada) e `soltar(&mut self)` (faixa nova). Testes: `rolar_e_voltar`.
  - `Player::linhas_da_letra_cheia(&self, linhas, pos, t, atual, destaque, largura, altura, estilo: Aparencia, tamanho: f32,
    bolinha: bool, reduzido: bool) -> Div`: a caixa das linhas (o laço de hoje com a `Aparencia`: família, peso, tamanho e alfa
    por distância; Brilho põe uma sombra clara e larga atrás da linha cantada) e, com destaque, palavras e bolinha ligada, um
    `canvas` do tamanho da linha cantada que mede as palavras com `shape_text` na largura e fonte dela (o índice do começo de cada
    `Palavra` da `letras::Linha`) e as da linha seguinte, chama `bolinha::posicao` e pinta a bolinha (um círculo branco, achatado na
    altura) e o anel (`paint_quad` com borda). A tela cheia e a prévia (Task 5) chamam esta função.
  - A base do tamanho é a de hoje (`largura / 22`, entre 24 e 52) vezes `letra_tamanho / 100`.
  - A rodinha na tela cheia chama `Rolagem::rolar` (uma linha por clique); a faixa nova chama `soltar`.
- [ ] **Step 1: teste** `rolar_e_voltar` (rolar 3 linhas: alvo = cantada − 3; depois de 4 s: a cantada; `soltar` zera).
- [ ] **Step 2–4:** falha, implementar, passa; `cargo build -p player`.

### Task 5: as Configurações com a prévia

**Files:** Modify `app/player/src/ui/configuracoes.rs` (o bloco das Letras)

**Interfaces:**
- Consumes: Tasks 1 e 4.
- Produces: em Configurações › Letras, "Estilo da letra em tela cheia" (seis fichas com o nome, a escolhida acesa),
  "Tamanho da letra" (− 100% +, de 10 em 10, entre 60% e 180%), "Bolinha" (interruptor) e uma prévia de 120 px de altura, fundo
  escuro, com três linhas inventadas ("primeira linha de exemplo", "a segunda linha anda", "e a terceira espera") cantadas palavra
  por palavra num laço de 6 s pela `linhas_da_letra_cheia`. Tudo grava em `ajustes` na hora.
- [ ] **Step 1:** implementar; `cargo build -p player`; conferir na cópia (Task 6).

### Task 6: conferir, release e documentos

- [ ] `cargo fmt --all`, clippy sem aviso, `cargo test --workspace`.
- [ ] Cópia muda: a tela cheia (Y) com uma faixa palavra por palavra (o YouTube Music tem muitas na Better Lyrics) em cada estilo,
  fotos em instantes seguidos para ver a bolinha andar e pular de linha, 60% e 180%, a rodinha e a volta, e a prévia nas
  Configurações. Não mostrar a letra no chat.
- [ ] Release (renomear os exes abertos), `app/README.md`, `docs/f4-letras.md` e AGENTS.md (seções 7 e 8).
