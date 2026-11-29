# Marca do Resona

Proposta de 26/11/2026: um morcego em voo, de curvas suaves e degradê (no espírito do Firefox). Todos os SVGs saem do
`gerar.py` (grade de 1024), então qualquer ajuste é feito lá e regenerado: `python gerar.py` dentro desta pasta. A folha
com tudo junto é a `folha.html` (a imagem dela, `folha.png`).

| Arquivo | O que é | Onde usar |
| --- | --- | --- |
| `resona-logo-noite.svg` | A logo: o morcego e o nome em branco | Fundos escuros (o app) |
| `resona-logo.svg` | A mesma, com o nome escuro | Fundos claros |
| `resona-icone.svg` | O ícone do app: o morcego sobre a noite | Ícone, atalho, barra de tarefas |
| `resona-morcego.svg` | O morcego sozinho, em degradê | Junto de outros elementos, tela de abertura |
| `resona-morcego-branco.svg` | O morcego numa cor só | Sobre foto ou cor, gravações, um tom só |
| `cinza/` | O mesmo morcego em cinza e branco (folha: `folha-cinza.html`, `folha-cinza.png`) | Ver abaixo |
| `chapado/` | A linha chapada (uma cor) com rosto e seis poses (folha: `folha-chapado.html`, `folha-chapado.png`) | Ver abaixo |
| `dark/` | A linha sombria: sete morcegos "devil", com caveira e emblemas (folha: `folha-dark.html`, `folha-dark.png`) | Ver abaixo |
| `dark2/` | Segunda rodada sombria: dez propostas, só as marcas (`gerar_dark2.py`, folha `folha-dark2.png`). Ele achou extravagantes | Histórico |
| `minimal/` | Rodada minimalista, como marca de app: rosto, círculo, voo limpo, asas, V (`gerar_minimal.py`, folha `folha-minimal.png`) | Em escolha |
| `serio/` | A linha séria: morcegos de verdade e simples, só com o olhar sério (folha: `folha-serio.html`, `folha-serio.png`) | Ver abaixo |
| `exploracao/` | A primeira rodada: morcego geométrico, morcego equalizador e o R | Histórico |

**A linha séria** (`serio/`, gerada por `gerar_serio.py`): depois da linha sombria, o Rafael pediu menos caveira e
demônio: um morcego normal, só com o olhar sério, como o do café nas costas. Uma cor só (preto `#0B0B0C` ou branco
`#F2F2F2`), com os vazados numa máscara. Todos usam a mesma cabeça: orelhas largas abrindo para fora, olhos de
pálpebra reta caída para dentro (o olhar sério), duas narinas e dois caninos. Em pé e retas, com nariz em triângulo e
cabeça grande, ela virava gato.

- **frente:** o morcego clássico, de asas abertas, com a garra do polegar no pulso e três recortes na borda.
- **erguido:** as asas erguidas em V.
- **pendurado:** de cabeça para baixo numa barra, enrolado nas asas.
- **cabeca:** só a cabeça, com as orelhas mais abertas e duas dobras de través em cada uma (sem as asas, a dobra é o que
  diz "morcego").
- **voo:** o morcego em voo da primeira proposta, com o olhar sério e a asa numa peça só.
- **disco:** o café da referência virou um vinil: o disco atrás e acima, o morcego na frente com um contorno vazado.
- **emblema:** o emblema da linha sombria (de que o Rafael gostou) com a cabeça de morcego de verdade no lugar da máscara.

Cada um tem `<nome>.svg`, `<nome>-branco.svg`, `icone-<nome>.svg` e as logos empilhadas com "RESONA"
(`logo-<nome>.svg`, `logo-<nome>-branco.svg`). A caixa de cada desenho é medida dos próprios caminhos pelo fontTools,
então mudar um desenho não pede medir de novo. Em 16 px, o mais forte é o de asas erguidas; o de frente fica fino num
ícone quadrado.

**A linha sombria** (`dark/`, gerada por `gerar_dark.py`): morcegos de frente, com pontas, olhos de raiva e caninos
vazados, no estilo dos emblemas de esports e de banda. Uma cor só, com os vazados numa máscara: preto `#0B0B0C`, branco
`#F2F2F2` ou vermelho `#E11D48`. Os desenhos são originais: as referências eram de bancos de imagem, e nada foi copiado.

- **emblema:** a cabeça de máscara de demônio entre duas lâminas curvas, com três garras de cada lado e duas divisas
  embaixo.
- **lua:** o morcego de olhos de raiva atravessando a lua, num círculo com anel.
- **caveira:** o crânio de morcego com orelhas largas (que leem como chifres), órbitas, presas e incisivos.
- **caveira-alada:** a caveira com as asas abertas a partir das têmporas.
- **escudo:** geométrico, de esports: a cabeça com crista e as asas subindo em pontas.
- **demonio:** chifres, asas recortadas com garra no punho, caninos e a cauda em ponta de lança.
- **monograma:** o R com orelhas e asas; o vão do R é um olho afiado.

Cada uma tem `<nome>.svg` (preto), `-branco` e `-sangue` (vermelho), `icone-<nome>.svg` (branco sobre o carvão
`#111113`), `icone-<nome>-sangue.svg` e a logo empilhada com "RESONA" em Instrument Sans Bold espaçada
(`logo-<nome>.svg`, `logo-<nome>-branco.svg`; as marcas têm a mesma área, para pesarem igual sobre o nome). As caixas dos
desenhos foram medidas desenhando cada um: mudou um desenho, meça de novo. Em 16 px, as mais fortes são a caveira, a
caveira alada e a lua; o emblema e o monograma pedem 32 px ou mais.

**A linha chapada** (`chapado/`, gerada por `gerar_chapado.py`): uma cor só, preto `#1D1D1F` ou claro `#F5F5F7`. Os
detalhes são recortes numa máscara, então o desenho funciona sobre qualquer fundo:

- **voo:** o morcego em voo com rosto: o olho amendoado e as separações da asa com o corpo (o corte do pescoço saiu: lia
  como sorriso).
- **frente:** de frente, asas abertas, com os olhos e dois caninos.
- **pendurado:** de cabeça para baixo, enrolado nas asas, pendurado numa barra.
- **cabeca:** só a cabeça, para ícone: orelhas largas com a dobra, nariz e caninos (sem eles, parecia gato ou coelho).
- **lua:** o morcego em voo vazado num círculo.
- **ouvindo:** a cabeça com ondas chegando às orelhas, o Modo Escuta.

Cada pose tem `<pose>.svg` (preto), `<pose>-branco.svg`, `icone-<pose>.svg` (claro sobre o grafite) e
`logo-<pose>.svg` / `logo-<pose>-branco.svg`. Em 16 px, os ícones mais fortes são a cabeça e a lua.

**Em cinza e branco** (`cinza/`), com os neutros da Apple (`#1D1D1F`, `#F5F5F7`, `#111113`):

- **Facetas**, na linha do Cursor: cada painel da asa num tom de cinza. `morcego-grafite` (escuro) e
  `morcego-grafite-claro` (claro); no escuro a asa de trás é a mais escura, no claro, a mais clara.
- **Prata:** degradês de branco a cinza, como metal (`morcego-prata`, para o escuro).
- **Chapado**, na linha da Apple: uma cor só, com o olho vazado (`morcego-preto`, `morcego-branco`).
- **Linha:** só os contornos (`morcego-linha`, `morcego-linha-noite`).
- Ícones (`icone-grafite`, `icone-prata`, `icone-preto`, `icone-branco`) e logos (`logo-grafite-noite`,
  `logo-grafite-claro`, `logo-prata-noite`, `logo-preto`, `logo-branco`) em cada uma.

- **O desenho:** a asa da frente são três painéis de membrana, um por espaço entre os dedos, cada um num tom e com uma
  sombra curta por baixo. O recorte em arcos da borda é o desenho do morcego e lembra ondas se espalhando (a ressonância).
  A asa de trás, menor e mais escura, dá a profundidade. O olho âmbar é o único ponto quente.
- **O nome** é a Instrument Sans SemiBold (a mesma fonte do app, licença OFL), convertida em contornos: o SVG não precisa da
  fonte instalada.
- **Cores:** rosa `#FF6EC4`, violeta `#A855F7`, azul `#3B8CFF`, olho `#FFC53D`, noite `#0E0B1E`.
- **Tamanhos pequenos:** conferido em pixels de verdade, o ícone lê como morcego em 24 e 32 px; em 16 px é uma mancha com a
  forma dele (normal nesse tamanho).
