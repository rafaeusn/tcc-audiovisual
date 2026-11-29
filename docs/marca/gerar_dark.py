"""A linha sombria do Resona: morcegos "devil", de frente, com pontas, olhos de raiva, caveira e emblemas.

Uso (dentro de docs/marca): python gerar_dark.py. Grava em dark/. Desenhos originais, no estilo dos emblemas de esports
e de banda (as referências do Rafael são de bancos de imagem: nada copiado delas).

Cada desenho é uma cor só; os vazados (olhos, cortes) saem de uma máscara, então funcionam sobre qualquer fundo.
"""

from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

from gerar import colocar, gravar, squircle, svg

AQUI = Path(__file__).resolve().parent
FONTE_FORTE = AQUI.parents[1] / "app" / "recursos" / "fontes" / "InstrumentSans-Bold.ttf"

PRETO, BRANCO, CARVAO, SANGUE = "#0B0B0C", "#F2F2F2", "#111113", "#E11D48"


# --- Ajudantes ------------------------------------------------------------------------------------------------------------


def sim(esquerda):
    """Polígono simétrico: os pontos da metade esquerda, do eixo (x = 512) em cima até o eixo embaixo."""
    direita = [(1024 - x, y) for x, y in reversed(esquerda[1:-1])]
    pontos = esquerda + direita
    return "M" + " L".join(f"{x:g} {y:g}" for x, y in pontos) + " Z"


def poli(pontos):
    return "M" + " L".join(f"{x:g} {y:g}" for x, y in pontos) + " Z"


def esp(pontos):
    """Os mesmos pontos do outro lado."""
    return [(1024 - x, y) for x, y in pontos]


def espelho_d(d):
    """Espelha um caminho de comandos absolutos (M, L, C, Q, Z) em torno de x = 512."""
    import re

    saida, par = [], 0
    for parte in re.findall(r"[A-Za-z]|-?\d+(?:\.\d+)?", d):
        if parte.isalpha():
            saida.append(parte)
            par = 0
            continue
        v = float(parte)
        saida.append(f"{1024 - v:g}" if par % 2 == 0 else f"{v:g}")
        par += 1
    return " ".join(saida)


def par(d):
    """O caminho e o espelho dele."""
    return [d, espelho_d(d)]


def desenho(id_, cor, positivo, mascara=(), caixa=(0, 0, 1024, 1024)):
    """Uma cor só: `positivo` (caminhos) e a máscara em camadas: (caminho ou elemento, "corta" | "volta"). O que
    "corta" vaza; o que "volta" devolve o desenho por cima do que foi cortado (para pôr uma figura sobre um vazado)."""
    x0, y0, x1, y1 = caixa
    f = 80
    caixa_m = f'x="{x0 - f}" y="{y0 - f}" width="{x1 - x0 + 2 * f}" height="{y1 - y0 + 2 * f}"'
    camadas = []
    for elemento, modo in mascara:
        cor_m = "#000" if modo == "corta" else "#fff"
        if elemento.startswith("<"):
            camadas.append(elemento.replace("COR", cor_m))
        else:
            camadas.append(f'<path d="{elemento}" fill="{cor_m}"/>')
    mascara_svg = (
        f'<mask id="{id_}" maskUnits="userSpaceOnUse" {caixa_m}><rect {caixa_m} fill="#fff"/>{"".join(camadas)}</mask>'
    )
    formas = "".join(p if p.startswith("<") else f'<path d="{p}"/>' for p in positivo)
    # Junta em ponta (as pontas ficam afiadas) e um traço fino da mesma cor para não haver emendas.
    grupo = (
        f'<g mask="url(#{id_})" fill="{cor}" stroke="{cor}" stroke-width="4" stroke-linejoin="miter" '
        f'stroke-miterlimit="10">{formas}</g>'
    )
    return f"<defs>{mascara_svg}</defs>{grupo}"


def traco(d, largura, modo="corta"):
    return (f'<path d="{d}" fill="none" stroke="COR" stroke-width="{largura}" stroke-linecap="round"/>', modo)


# --- 1. Emblema: as asas em lâminas curvas ao redor da cabeça --------------------------------------------------------------

LAMINA = "M404 160 C266 226 160 360 166 506 C172 620 256 712 390 774 C300 690 244 606 242 504 C240 388 296 276 404 160 Z"
# As garras: pontas curvas que saem da lâmina e descem em diagonal para o centro, como os dedos da asa.
GARRAS = [
    "M242 392 C304 420 356 466 398 532 C350 500 296 476 248 462 Z",
    "M250 516 C312 538 358 572 398 626 C350 604 302 588 262 578 Z",
    "M290 628 C342 642 382 664 418 702 C376 690 336 682 306 676 Z",
]
# A cabeça: máscara de demônio, orelhas como chifres, pontas nas bochechas e o queixo em ponta.
CABECA_EMBLEMA = [
    (512, 326), (490, 338), (438, 190), (428, 344), (398, 370), (422, 408), (410, 454), (452, 482), (488, 524), (512, 566),
]
OLHO_RAIVA = [(434, 392), (502, 422), (496, 440), (452, 438)]


def emblema(id_, cor):
    positivo = par(LAMINA) + [sim(CABECA_EMBLEMA)]
    for g in GARRAS:
        positivo += par(g)
    positivo += [sim([(512, 602), (432, 572), (432, 610), (512, 682)]), sim([(512, 694), (462, 664), (462, 694), (512, 756)])]
    mascara = [
        (poli(OLHO_RAIVA), "corta"), (poli(esp(OLHO_RAIVA)), "corta"),
        (poli([(496, 478), (506, 500), (510, 480)]), "corta"), (poli([(528, 478), (518, 500), (514, 480)]), "corta"),
    ]
    return desenho(id_, cor, positivo, mascara)


# --- 2. Lua sombria: o morcego atravessando a lua, num círculo ----------------------------------------------------------------

ASA_LUA = (
    "M468 482 C420 424 330 384 214 374 C170 374 130 392 104 424 "
    "Q150 452 170 524 Q222 504 262 574 Q322 544 360 626 Q410 606 456 646 Z"
)
CORPO_LUA = "M512 424 C560 442 580 502 572 562 C562 622 542 682 512 744 C482 682 462 622 452 562 C444 502 464 442 512 424 Z"
ORELHA_LUA = [(476, 384), (446, 250), (500, 352)]
OLHO_LUA = [(478, 392), (508, 406), (502, 418), (484, 414)]


def lua(id_, cor):
    figura = par(ASA_LUA) + [CORPO_LUA, poli(ORELHA_LUA), poli(esp(ORELHA_LUA))]
    formas = "".join(f'<path d="{d}" fill="COR"/>' for d in figura) + '<ellipse cx="512" cy="404" rx="56" ry="52" fill="COR"/>'
    rosto = (
        f'<path d="{poli(OLHO_LUA)}" fill="COR"/><path d="{poli(esp(OLHO_LUA))}" fill="COR"/>'
        f'<path d="{poli([(500, 446), (506, 468), (512, 448)])}" fill="COR"/>'
        f'<path d="{poli([(524, 446), (518, 468), (512, 448)])}" fill="COR"/>'
    )
    # O morcego maior que a lua: as asas entram no anel.
    escala = '<g transform="translate(512 520) scale(1.3) translate(-512 -520)">{}</g>'
    mascara = [
        ('<circle cx="512" cy="470" r="292" fill="COR"/>', "corta"),
        ('<circle cx="512" cy="512" r="404" fill="none" stroke="COR" stroke-width="12"/>', "corta"),
        (escala.format(formas), "volta"),
        (escala.format(rosto), "corta"),
    ]
    return desenho(id_, cor, ['<circle cx="512" cy="512" r="440"/>'], mascara)


# --- 3. Caveira de morcego (e alada) -----------------------------------------------------------------------------------------

CRANIO = [
    (512, 296), (462, 302), (420, 330), (398, 380), (392, 432), (356, 470), (388, 502), (414, 524),
    (440, 572), (466, 608), (488, 626), (512, 632),
]
# Orelha de morcego, larga (a fina virava chifre de bode).
ORELHA_OSSO = [(446, 328), (330, 178), (356, 302), (394, 384)]
ORBITA = [(416, 408), (492, 430), (488, 480), (446, 492), (408, 452)]
NARINA = [(496, 512), (508, 544), (488, 536)]
PRESA = [(462, 612), (490, 624), (474, 712)]
INCISIVO = [(494, 628), (506, 630), (500, 656)]
ASA_OSSO = (
    "M406 432 C330 336 248 254 122 210 C152 262 164 304 154 346 C196 344 228 372 234 414 "
    "C270 404 300 426 310 466 C342 456 372 478 384 510 Z"
)


def caveira(id_, cor, alada=False):
    positivo = [sim(CRANIO), poli(ORELHA_OSSO), poli(esp(ORELHA_OSSO)), poli(PRESA), poli(esp(PRESA))]
    positivo += [poli(INCISIVO), poli(esp(INCISIVO))]
    if alada:
        # As asas maiores, abrindo a partir da têmpora.
        asas = "".join(f'<path d="{d}"/>' for d in par(ASA_OSSO))
        positivo = [f'<g transform="translate(512 470) scale(1.22) translate(-512 -470)">{asas}</g>'] + positivo
    mascara = [
        (poli(ORBITA), "corta"), (poli(esp(ORBITA)), "corta"),
        (poli(NARINA), "corta"), (poli(esp(NARINA)), "corta"),
        traco("M448 592 C476 610 548 610 576 592", 10),
        traco("M418 334 C398 290 382 248 372 214", 10),
        traco("M606 334 C626 290 642 248 652 214", 10),
        traco("M398 470 C420 486 436 506 444 528", 9),
        traco("M626 470 C604 486 588 506 580 528", 9),
    ]
    if alada:
        # A separação entre as asas e a caveira.
        mascara += [traco("M404 440 C392 470 392 500 404 520", 12), traco("M620 440 C632 470 632 500 620 520", 12)]
    return desenho(id_, cor, positivo, mascara)


# --- 4. Escudo geométrico (esports) ---------------------------------------------------------------------------------------------

CABECA_ESCUDO = [(512, 330), (478, 348), (418, 204), (408, 372), (388, 452), (430, 532), (512, 594)]
# A asa subindo na diagonal, com as pontas da borda de baixo.
ASA_ESCUDO = [(420, 418), (118, 326), (188, 408), (106, 448), (228, 470), (176, 522), (298, 512), (250, 566), (424, 532)]
OLHO_ESCUDO = [(418, 420), (502, 456), (494, 484), (440, 478)]


def escudo(id_, cor):
    positivo = [sim(CABECA_ESCUDO), poli(ASA_ESCUDO), poli(esp(ASA_ESCUDO))]
    mascara = [
        (poli(OLHO_ESCUDO), "corta"), (poli(esp(OLHO_ESCUDO)), "corta"),
        # A crista no meio da testa e as separações das asas.
        (poli([(504, 380), (520, 380), (512, 440)]), "corta"),
        traco("M418 428 L398 528", 12), traco("M606 428 L626 528", 12),
    ]
    return desenho(id_, cor, positivo, mascara)


# --- 5. Demônio: chifres, olhos de raiva, caninos e a cauda em ponta -----------------------------------------------------------

CHIFRE = "M468 378 C434 340 422 290 446 236 C456 288 474 328 504 354 Z"
ASA_DEMONIO = (
    "M452 462 C402 402 332 344 252 324 L264 290 L234 318 C190 322 140 352 100 402 "
    "Q150 422 160 484 Q210 474 236 534 Q290 504 318 574 Q370 544 400 604 L458 562 Z"
)
CORPO_DEMONIO = "M512 474 C556 494 566 544 560 594 C552 644 534 684 512 716 C490 684 472 644 464 594 C458 544 468 494 512 474 Z"
OLHO_DEMONIO = [(468, 418), (506, 436), (500, 450), (476, 446)]


def demonio(id_, cor):
    positivo = par(CHIFRE) + par(ASA_DEMONIO) + [CORPO_DEMONIO, '<circle cx="512" cy="436" r="74"/>']
    positivo += [
        '<path d="M512 712 C512 770 566 800 612 780 C644 766 654 738 640 716" fill="none" stroke-width="16" '
        'stroke-linecap="round"/>',
        poli([(622, 734), (648, 686), (664, 742)]),
    ]
    mascara = [
        (poli(OLHO_DEMONIO), "corta"), (poli(esp(OLHO_DEMONIO)), "corta"),
        (poli([(490, 476), (500, 502), (508, 478)]), "corta"), (poli([(534, 476), (524, 502), (516, 478)]), "corta"),
        traco("M470 504 C462 548 466 596 486 640", 9), traco("M554 504 C562 548 558 596 538 640", 9),
    ]
    return desenho(id_, cor, positivo, mascara)


# --- 6. Monograma: o R que vira morcego ------------------------------------------------------------------------------------------

ASA_R = "M420 462 C360 412 270 380 150 380 Q190 420 186 480 Q240 470 262 526 Q320 506 344 568 Q392 552 420 590 Z"


def monograma(id_, cor):
    r = (
        "M404 318 L404 720 L484 720 L484 560 L520 560 L600 720 L690 720 L598 548 "
        "C650 524 680 484 680 434 C680 362 626 318 548 318 Z"
    )
    orelhas = [poli([(404, 322), (412, 220), (466, 318)]), poli([(560, 320), (632, 222), (640, 344)])]
    positivo = par(ASA_R) + [r] + orelhas
    # O vão do R é um olho afiado: canto de fora em ponta e a pálpebra inclinada de raiva.
    contra = poli([(484, 400), (586, 422), (604, 450), (568, 478), (484, 478)])
    mascara = [(contra, "corta"), traco("M404 470 L404 560", 12), traco("M620 460 L612 560", 12)]
    return desenho(id_, cor, positivo, mascara)


# --- O nome: caixa alta, negrito e espaçado -------------------------------------------------------------------------------------


def nome_forte(texto="RESONA", altura=240, espaco=0.14):
    fonte = TTFont(FONTE_FORTE)
    glifos = fonte.getGlyphSet()
    mapa = fonte.getBestCmap()
    escala = altura / fonte["head"].unitsPerEm
    caneta = SVGPathPen(glifos)
    x = 0.0
    for letra in texto:
        g = glifos[mapa[ord(letra)]]
        g.draw(TransformPen(caneta, (escala, 0, 0, -escala, x, altura)))
        x += g.width * escala + espaco * altura
    return caneta.getCommands(), x - espaco * altura


# As caixas foram medidas desenhando cada um (os pixels escuros), não estimadas: uma caixa menor que o desenho tira ele
# do centro e corta as pontas nos ícones e nas logos. Mudou um desenho, meça de novo.
DESENHOS = {
    "emblema": (emblema, (164, 154, 860, 780)),
    "lua": (lua, (70, 70, 954, 954)),
    "caveira": (lambda i, c: caveira(i, c), (327, 172, 697, 724)),
    "caveira-alada": (lambda i, c: caveira(i, c, alada=True), (32, 149, 992, 724)),
    "escudo": (escudo, (101, 196, 923, 596)),
    "demonio": (demonio, (97, 230, 927, 794)),
    "monograma": (monograma, (146, 214, 878, 722)),
}


def main():
    caminho, largura_nome = nome_forte()
    for nome, (fazer, caixa) in DESENHOS.items():
        x0, y0, x1, y1 = caixa
        prop = (x1 - x0) / (y1 - y0)
        larg = 860 if prop >= 1 else 860 * prop
        for sufixo, cor in (("", PRETO), ("-branco", BRANCO), ("-sangue", SANGUE)):
            gravar(f"dark/{nome}{sufixo}.svg", svg(colocar(fazer(f"{nome}{sufixo}", cor), caixa, 512, 512, larg), titulo="Resona"))
        icone = squircle(CARVAO) + colocar(fazer(f"i-{nome}", BRANCO), caixa, 512, 512, larg * 0.82)
        gravar(f"dark/icone-{nome}.svg", svg(icone, titulo="Resona"))
        icone_s = squircle(CARVAO) + colocar(fazer(f"is-{nome}", SANGUE), caixa, 512, 512, larg * 0.82)
        gravar(f"dark/icone-{nome}-sangue.svg", svg(icone_s, titulo="Resona"))
        # A logo: a marca em cima, o nome embaixo (o emblema pede o empilhado). Todas as marcas com a mesma área, para
        # o mesmo peso sobre o nome (pela largura, as largas ficavam miúdas), e a alta não passa de 520.
        area = 460 * 460
        marca_h = min((area / prop) ** 0.5, 520)
        marca_w = marca_h * prop
        w = max(largura_nome, marca_w) + 80
        h = marca_h + 60 + 240 + 40
        for sufixo, cor in (("", PRETO), ("-branco", BRANCO)):
            conteudo = colocar(fazer(f"l-{nome}{sufixo}", cor), caixa, w / 2, 40 + marca_h / 2, marca_w) + (
                f'<path transform="translate({(w - largura_nome) / 2:g} {40 + marca_h + 60:g})" d="{caminho}" '
                f'fill="{cor}"/>'
            )
            gravar(f"dark/logo-{nome}{sufixo}.svg", svg(conteudo, w=w, h=h, titulo="Resona"))
    print("ok", len(DESENHOS))


if __name__ == "__main__":
    main()
