# Fase 2 do plano v3: Modo Escuta preciso + reconhecer (desenho)

27/11/2026. Fonte: [`docs/plano-v3.md`](../../plano-v3.md), seção 4 (fase 2), seções 3.3 e 6 (riscos), e a seção 3.4 do
[plano v2](../../plano-v2.md) (reconhecer pelo som). Nada aqui é novo em relação ao plano: este documento só divide a
fase em partes e diz como cada uma encaixa no código de hoje.

## Para quê

Hoje o visual só é conduzido pela pré-análise (drop exato, batidas reais, trechos) quando a música é do próprio Player
(`aplicar_preanalise` olha só `origem_local`). Com outro app tocando (Spotifast, Spotify, navegador), o visual é só o ao
vivo. O modo preciso leva a condução da pré-análise para a música de qualquer app. É o diferencial do TCC (plano v3,
seção 5). O reconhecimento pelo som cobre o que não diz o que toca e devolve o ISRC que a fase 3 usa.

## O que entra (do plano)

1. Reconhecer a música pelo SMTC ou pelo som (o algoritmo do SongRec).
2. Achar a gravação num provedor ou no computador.
3. Pré-analisar.
4. Alinhar a análise com o som ao vivo: realinhar a cada 10 s e quando a posição pula.
5. Conduzir o visual pelo modo arquivo; voltar ao ao vivo se a confiança cair.
6. O botão "o que está tocando?" na Ilha e no topo.
7. Etiquetar e pôr capa nas músicas locais sem etiqueta.
8. O ISRC das faixas reconhecidas.
9. Compassos que não são 4/4.

Fora: tudo das fases 3 em diante. O Modo Escuta continua funcionando sem provedor nenhum e sem reconhecimento (regra 2
e risco do plano).

## As partes

| Parte | O que faz | Itens |
| --- | --- | --- |
| 1 | O modo preciso pelo "tocando agora" do Windows | 1 (SMTC), 2 (provedor), 3, 4, 5 |
| 2 | Achar no computador: a música de outro app que existe na biblioteca usa o arquivo | 2 (computador) |
| 3 | Reconhecer pelo som (SongRec): o botão, o Modo Escuta sem SMTC, o ISRC | 1 (som), 6, 8 |
| 4 | Etiquetar e pôr capa nas músicas locais sem etiqueta | 7 |
| 5 | Compassos que não são 4/4 na pré-análise | 9 |

A ordem segue a dependência: a 3 alimenta a 1 e a 4; a 5 é independente e fica por último.

## Parte 1: como encaixa

**A faixa de fora vira uma faixa de serviço.** O SMTC dá título, artista, álbum, duração e posição. O Player monta com
isso uma `biblioteca::Musica` com `remota.servico = "escuta"` e a chave `escuta:<código do título e do artista>`. Nenhum
provedor se chama "escuta", então `pares::quem_toca` manda para o Match: o provedor com busca e áudio (hoje o YouTube
Music) acha a gravação pelo casador da F6 (pisos de título e artista, desconto de outra versão) e dá o endereço. O par
fica em `pares.json` como os outros; "Procurar outra gravação" vale igual.

**Pré-análise.** A faixa de fora entra na prioridade da thread de pré-análise (`guiar_a_preanalise`) depois da música de
agora do Player, com a chave do par (`AlvoRemoto.par`): o cache guarda pela gravação, como no Match.

**Alinhamento.** A thread da escuta guarda os últimos 12 s do fluxo espectral ao vivo (`Bandas::flux`) com o instante de
cada passo. Um módulo puro (`alinhar.rs`) monta, da pré-análise, a curva de ataques (`Analise::ataques`, cada ataque um
pulso suavizado) e compara com o ao vivo por correlação normalizada, procurando o deslocamento perto da posição que o
SMTC diz (±20 s na primeira vez, porque o clipe pode ter introdução diferente; ±3 s depois). Devolve o deslocamento e a
confiança (o pico da correlação e quanto ele se destaca do segundo melhor).

**Relógio.** Alinhado, o instante da música é `t = t_alinhado + (agora − instante_do_alinhamento)`, parado enquanto o app
pausa. Realinha a cada 10 s e logo quando a posição do SMTC se afasta mais de 2 s do relógio (a pessoa pulou).

**Confiança.** Abaixo do limiar, ou sem alinhamento novo por 30 s, o visual volta ao ao vivo, como hoje. O limiar é
medido com músicas de verdade.

**Na tela.** A etiqueta "Pré-analisada" e o mapa da música no painel passam a valer também para a música de fora
alinhada, pela mesma análise.

## Riscos (do plano)

- A versão achada não é a mesma (ao vivo, remix, edição de rádio): o alinhamento não passa no limiar e o visual fica no
  ao vivo.
- Cada música ouvida fora do Player é baixada uma vez para a pré-análise (regra 1 permite; regra 2: nada é salvo como
  arquivo de música, só a análise).

## O que fica para quem implementa

Os nomes dos tipos, o limiar exato de confiança e o tamanho da janela, medidos com a música que o Rafael estiver ouvindo
(cópia de teste ouvindo o som do PC, sem tocar nada por cima).
