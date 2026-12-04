# Fase 4, parte 3: o cartão para compartilhar — plano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a pessoa escolhe até 12 linhas da letra e o app faz uma imagem (quadrada ou de story) com elas, a capa, o título, o
artista e o crédito da fonte, para copiar ou salvar.

**Architecture:** um crate novo, `cartao`, sem janela: monta o cartão como SVG (fundo, capa, textos já quebrados) e o desenha com
o `resvg` (que o GPUI já usa), com as fontes do app e as do Windows de reserva (japonês, coreano, chinês), devolvendo o PNG. No
Player, um modo de escolher linhas na letra em tela cheia, uma barra com as ações, e o desenho numa thread.

**Tech Stack:** Rust 2024, `resvg`/`usvg` 0.45 e `ttf-parser` (já no `Cargo.lock`), GPUI 0.2.2 (área de transferência com imagem,
`prompt_for_new_path`).

**Spec:** [`docs/superpowers/specs/2026-11-29-fase4-letras3-design.md`](../specs/2026-11-29-fase4-letras3-design.md), parte 3.

## Global Constraints

- Quadrado 1080 × 1080; story 1080 × 1920. Até 12 linhas.
- As linhas grandes; embaixo a capa, o título e o artista; no fim o crédito ("Letra: <fonte>"). Sem marca do app (o logo do
  Resona ainda não foi escolhido).
- Cores tiradas da capa: a cor média dos pixels, escurecida até o texto branco ler com contraste de pelo menos 4,5:1; sem capa,
  um cinza escuro.
- Nenhuma letra de verdade nos testes (linhas inventadas). Nada vai para a internet: o cartão é feito no computador.
- Medidas da interface por `ui/medidas.rs`; textos em português; `cargo fmt`, clippy sem aviso, testes; `cargo deny` (as licenças
  do `resvg` e do `ttf-parser` são MIT/Apache, já permitidas); a release no fim.

## Review Focus

1. Letra em outra escrita (japonês, coreano, chinês): as letras aparecem (fonte de reserva do Windows), não caixinhas vazias.
2. Linha muito longa ou palavra sem espaço: quebra dentro da largura do cartão, sem sair da imagem.
3. 12 linhas longas no quadrado: o tamanho da letra diminui até caber; nada é cortado.
4. Música sem capa (uma do Modo Escuta sem capa): o cartão sai com o cinza escuro e sem o quadro da capa.
5. Fechar a tela cheia ou trocar de música no meio da escolha: o modo de escolher sai e nada fica preso.

---

### Task 1: o crate `cartao`

**Files:** Create `app/crates/cartao/{Cargo.toml,src/lib.rs}`; Modify `app/Cargo.toml` (workspace)

**Interfaces:**
- Produces:
  - `pub enum Formato { Quadrado, Story }` com `tamanho(self) -> (u32, u32)` = (1080, 1080) e (1080, 1920).
  - `pub struct Capa { pub largura: u32, pub altura: u32, pub rgba: Vec<u8> }`.
  - `pub struct Pedido { pub linhas: Vec<String>, pub titulo: String, pub artista: String, pub credito: String, pub capa:
    Option<Capa>, pub formato: Formato }`.
  - `pub struct Fontes` (o banco de fontes do `usvg`): `Fontes::novas(principais: Vec<Vec<u8>>) -> Self` carrega as do app e as do
    sistema (para as escritas que elas não têm).
  - `pub fn desenhar(p: &Pedido, fontes: &Fontes) -> Result<Vec<u8>, String>` (o PNG).
  - Puras, testadas: `pub fn cores(capa: Option<&Capa>) -> Cores` (`Cores { fundo: [u8; 3], texto: [u8; 3], apoio: [u8; 3] }`),
    `pub fn contraste(a: [u8; 3], b: [u8; 3]) -> f32` (WCAG), `pub fn quebrar(texto: &str, largura: f32, medir: impl Fn(&str) ->
    f32) -> Vec<String>` (por palavra; palavra maior que a largura é partida por letra), `fn svg(p: &Pedido, linhas: &[String],
    tamanho_da_letra: f32, cores: &Cores, capa_png: Option<&str>) -> String` (texto escapado: `&`, `<`, `>`, `"`).
  - A medida do texto usa o `ttf-parser` na fonte principal (Instrument Sans negrito); letra que ela não tem conta 1 em.
  - O tamanho da letra começa em 64 px e desce de 4 em 4 até 28 enquanto o bloco de linhas não cabe na altura livre.
- [ ] **Step 1: testes**: `quebra_as_linhas` (frase longa em duas; uma palavra de 60 letras partida; vazia), `cores_tem_contraste`
  (uma capa amarela clara, uma branca e uma preta: `contraste(fundo, texto) >= 4.5`; sem capa, o cinza), `svg_escapa_e_tem_tudo`
  (uma linha com `<&>` escapada; o título, o artista e o crédito no SVG), `desenha_um_png` (com a fonte do app: o PNG começa
  com a assinatura PNG e tem 1080 × 1080; e 1080 × 1920 no story), `doze_linhas_longas_cabem` (o tamanho escolhido < 64 e o bloco
  cabe).
- [ ] **Step 2–4:** falha, implementar, passa (`cargo test -p cartao`).

### Task 2: escolher as linhas

**Files:** Create `app/player/src/cartao_da_letra.rs`; Modify `app/player/src/app.rs`

**Interfaces:**
- Produces: `pub struct Escolha { pub chave: String, pub linhas: BTreeSet<usize>, pub formato: cartao::Formato }` com
  `alternar(&mut self, i: usize) -> bool` (no máximo `MAXIMO_DE_LINHAS` = 12; devolve se mudou) e `textos(&self, linhas:
  &[letras::Linha]) -> Vec<String>` (na ordem da letra, sem as vazias); `pub fn nome_do_arquivo(titulo: &str, artista: &str) ->
  String` ("<artista> - <título> (letra).png", sem os caracteres que o Windows não aceita, até 120 letras). `Player.cartao:
  Option<Escolha>`.
- [ ] **Step 1: testes**: `escolhe_ate_doze` (a 13ª não entra; tirar uma libera), `textos_na_ordem` (escolher 5, 1, 3 dá 1, 3, 5;
  linha vazia sai), `nome_sem_caracteres_proibidos` (`a/b:c?` vira `a b c`).
- [ ] **Step 2–4:** falha, implementar, passa.

### Task 3: o modo de escolher na tela cheia e as ações

**Files:** Modify `app/player/src/ui/letra_cheia.rs`, `app/player/src/ui/painel/letra.rs`, `app/player/src/app/letra.rs`,
`app/player/Cargo.toml`, `app/player/src/recursos.rs` (os bytes das fontes)

**Interfaces:**
- Consumes: Tasks 1 e 2.
- Produces:
  - Um botão "Compartilhar" (ícone de compartilhar) no rodapé da letra do módulo (e da aba Letra) e da tela cheia; no módulo, ele
    abre a tela cheia já no modo de escolher.
  - No modo: clicar numa linha a marca (fundo claro e um ✓) ou desmarca; a letra para de seguir a música (fica onde está; a
    rodinha rola); no rodapé, "N de 12 linhas", Quadrado | Story, "Copiar imagem", "Salvar imagem" e "Pronto"; Esc sai. Trocar de
    música ou fechar a tela cheia sai do modo.
  - `Player::fazer_cartao(acao: AcaoDoCartao)` (`Copiar` ou `Salvar(PathBuf)`): monta o `cartao::Pedido` (as linhas como estão na
    tela, o título, o artista, "Letra: <fonte>", a capa de `midia.capa` em RGBA) e desenha numa thread; pronto, copia
    (`ClipboardItem` com a imagem PNG) ou grava no arquivo; o aviso diz "Imagem copiada" ou "Imagem salva em <pasta>", ou o erro.
    "Salvar" abre a janela de salvar do Windows (`prompt_for_new_path`) na pasta Imagens, com o nome de `nome_do_arquivo`.
  - As `cartao::Fontes` são carregadas uma vez, na thread, no primeiro cartão.
- [ ] **Step 1:** implementar; `cargo build -p player`.

### Task 4: conferir, release e documentos

- [ ] `cargo fmt --all`, clippy sem aviso, `cargo test --workspace`, `cargo deny` no CI.
- [ ] Cópia muda: escolher três linhas na tela cheia, salvar o quadrado e o story (num arquivo do scratchpad) e olhar as imagens;
  uma música sem capa; uma linha em outra escrita (uma letra inventada posta no banco de teste, como na F5). Não mostrar letra
  de verdade no chat.
- [ ] Release, `app/README.md`, `docs/f4-letras.md`, AGENTS.md (seções 4, 7 e 8).
