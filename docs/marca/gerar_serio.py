"""A linha séria do Resona: morcegos de verdade e simples, só com o olhar sério.

Uso (dentro de docs/marca): python gerar_serio.py. Grava em serio/. Pedido de 26/11/2026: menos caveira e demônio, um
morcego normal de olhar sério, como o morcego que leva um café nas costas (a referência é de banco de imagem: nada
copiado). Cada desenho é uma cor só; os vazados (olhos, caninos, cortes) saem de uma máscara. A caixa de cada desenho é
medida dos próprios caminhos, então mudar um desenho não pede medir de novo.
"""

import math
import re

from fontTools.pens.boundsPen import BoundsPen
from fontTools.svgLib.path import parse_path

from gerar import FORMAS, colocar, gravar, squircle, svg
from gerar_dark import BRANCO, CARVAO, GARRAS, LAMINA, PRETO, desenho, nome_forte, par, sim, traco

# --- Ajudantes ------------------------------------------------------------------------------------------------------------


def elipse(cx, cy, rx, ry):
    return f"M{cx - rx:g} {cy:g} A{rx:g} {ry:g} 0 1 0 {cx + rx:g} {cy:g} A{rx:g} {ry:g} 0 1 0 {cx - rx:g} {cy:g} Z"


def mover(d, dx=0.0, dy=0.0, sx=1.0, sy=None):
    """Escala e desloca um caminho de comandos absolutos com pares x y (M, L, C, Q e Z)."""
    sy = sx if sy is None else sy
    saida, i = [], 0
    for parte in re.findall(r"[A-Za-z]|-?\d+(?:\.\d+)?", d):
        if parte.isalpha():
            saida.append(parte)
            i = 0
            continue
        v = float(parte)
        saida.append(f"{round(dx + sx * v if i % 2 == 0 else dy + sy * v, 1):g}")
        i += 1
    return " ".join(saida)


def caixa_de(positivo, folga=5):
    """A caixa do desenho, medida dos caminhos (o traço da mesma cor soma até 4 de cada lado)."""
    x0 = y0 = math.inf
    x1 = y1 = -math.inf
    for d in positivo:
        if d.startswith("<"):
            d = re.search(r'd="([^"]+)"', d).group(1)
        caneta = BoundsPen(None)
        parse_path(d, caneta)
        a, b, c, e = caneta.bounds
        x0, y0, x1, y1 = min(x0, a), min(y0, b), max(x1, c), max(y1, e)
    return (math.floor(x0 - folga), math.floor(y0 - folga), math.ceil(x1 + folga), math.ceil(y1 + folga))


# --- A cabeça de frente ---------------------------------------------------------------------------------------------------
#
# Na origem, em escala 1 tem 192 de largura. As orelhas são largas e abrem para fora, como as da cabeça chapada: em pé e
# retas, com o nariz em triângulo, a cabeça virava gato. Os olhos têm a pálpebra reta, caída para dentro: é ela que faz
# o olhar sério (sem a ponta afiada dos olhos de raiva da linha sombria). Nariz de morcego (duas narinas) e dois caninos.

ORELHA = "M-75 -23 C-100 -54 -116 -92 -121 -136 C-122 -144 -116 -148 -109 -144 C-68 -128 -32 -104 -9 -74 Z"
OLHO = "M-58 -12 L-18 0 C-22 18 -56 16 -58 -12 Z"
NARINA = "M-12 24 C-12 20 -4 20 -4 25 C-4 29 -12 29 -12 24 Z"
CANINO = "M-17 42 L-5 42 L-11 59 Z"


def cabeca(cx, cy, s=1.0, virada=False, caninos=True):
    """A cabeça em (cx, cy) na escala s; `virada` é de cabeça para baixo (o morcego pendurado)."""
    sy = -s if virada else s

    def os_dois(d):
        return [mover(d, cx, cy, s, sy), mover(d, cx, cy, -s, sy)]

    positivo = [elipse(cx, cy, 96 * s, 84 * s)] + os_dois(ORELHA)
    cortes = os_dois(OLHO) + os_dois(NARINA) + (os_dois(CANINO) if caninos else [])
    return positivo, [(d, "corta") for d in cortes]


# --- 1. De frente, asas abertas -------------------------------------------------------------------------------------------

# O morcego clássico: a cabeça pequena perto das asas grandes (cabeça grande é mascote, e mascote vira gato), o pulso
# alto com a garra do polegar e três recortes na borda de baixo.
ASA_ABERTA = (
    "M478 500 C430 440 370 380 306 352 L298 322 L288 354 C240 360 150 376 84 410 "
    "Q150 463 152 548 Q216 533 262 580 Q329 569 378 616 Q426 586 480 600 Z"
)


def de_frente(cx=512, cy=520, s=1.0):
    """O morcego de frente com as asas abertas, centrado em (cx, cy) na escala s (em escala 1, o centro é 512, 520)."""

    def m(d):
        return mover(d, cx - s * 512, cy - s * 520, s)

    cab, rosto = cabeca(cx, cy + s * (440 - 520), 0.82 * s)
    positivo = [m(ASA_ABERTA), m(par(ASA_ABERTA)[1]), elipse(cx, cy + s * 28, 52 * s, 76 * s)] + cab
    separacoes = [
        traco(m("M470 508 C462 540 464 572 476 598"), 10 * s),
        traco(m("M554 508 C562 540 560 572 548 598"), 10 * s),
    ]
    return positivo, rosto + separacoes


# --- 2. Asas erguidas -----------------------------------------------------------------------------------------------------

ASA_ERGUIDA = (
    "M476 540 C440 460 390 360 352 300 L346 266 L332 298 C290 270 220 246 164 236 "
    "Q202 302 172 372 Q231 404 240 470 Q308 489 340 552 Q419 560 478 612 Z"
)


def erguido():
    cab, rosto = cabeca(512, 474, 0.86)
    positivo = par(ASA_ERGUIDA) + [elipse(512, 590, 54, 74)] + cab
    separacoes = [traco("M466 548 C458 580 460 606 472 626", 10), traco("M558 548 C566 580 564 606 552 626", 10)]
    return positivo, rosto + separacoes


# --- 3. Pendurado, enrolado nas asas, de cabeça para baixo --------------------------------------------------------------


def pendurado():
    barra = "M392 214 L632 214 Q644 214 644 223 Q644 232 632 232 L392 232 Q380 232 380 223 Q380 214 392 214 Z"
    pe = "M488 230 C484 250 486 268 494 284 L506 284 C500 268 500 250 504 230 Z"
    casulo = "M512 274 C612 274 650 370 640 490 C632 590 584 670 512 694 C440 670 392 590 384 490 C374 370 412 274 512 274 Z"
    cab, rosto = cabeca(512, 690, 0.92, virada=True)
    positivo = [barra, casulo] + par(pe) + cab
    dobras = [
        traco("M512 306 C502 390 502 490 512 570", 9),
        traco("M452 334 C434 406 438 490 466 558", 8),
        traco("M572 334 C590 406 586 490 558 558", 8),
        # A separação da cabeça e das asas.
        traco("M440 634 C476 660 548 660 584 634", 10),
    ]
    return positivo, dobras + rosto


# --- 4. Só a cabeça, para ícone -------------------------------------------------------------------------------------------


# Sozinha, a cabeça perde as asas, que são o que diz "morcego": as orelhas abrem mais para os lados e ganham as dobras
# de través (orelha de gato não tem dobra).
ORELHA_LARGA = "M-78 -20 C-108 -40 -136 -70 -148 -110 C-151 -120 -145 -126 -136 -123 C-88 -116 -40 -100 -12 -74 Z"
DOBRAS = ("M-50 -88 L-84 -58", "M-86 -106 L-118 -80")


def so_cabeca():
    s = 2.4
    cab, rosto = cabeca(512, 600, s)
    positivo = [cab[0], mover(ORELHA_LARGA, 512, 600, s), mover(ORELHA_LARGA, 512, 600, -s, s)]
    dobras = [traco(mover(d, 512, 600, sx, s), 18) for d in DOBRAS for sx in (s, -s)]
    return positivo, rosto + dobras


# --- 5. Em voo: o morcego da primeira proposta, com o olhar sério -------------------------------------------------------


# A asa da frente numa peça só: os três painéis do degradê se encostam, e numa cor só as emendas apareciam em tamanho
# pequeno (o traço da mesma cor some quando o desenho encolhe).
ASA_VOO = (
    "M604 470 C548 362 486 282 420 230 C330 160 240 148 148 164 Q252 282 120 380 Q272 418 250 560 "
    "Q392 520 520 640 L620 610 Z"
)


def voo():
    positivo = [ASA_VOO] + [d for nome, d in FORMAS if nome in ("longe", "corpo", "orelha")]
    mascara = [
        ("M714 402 L756 414 C752 432 722 436 714 402 Z", "corta"),
        traco("M592 486 C612 560 616 636 580 700", 10),
        traco("M706 478 C738 496 748 526 746 556", 9),
    ]
    return positivo, mascara


# --- 6. Com o disco nas costas (o café do morcego da referência virou um vinil) ------------------------------------------


def disco():
    # O disco atrás e acima, com o selo inteiro à vista; as asas passam das bordas dele.
    bicho, rosto = de_frente(512, 650, 0.92)
    vinil = elipse(512, 320, 236, 236)
    sulcos = [
        (f'<circle cx="512" cy="320" r="{r}" fill="none" stroke="COR" stroke-width="{w}"/>', "corta")
        for r, w in ((204, 7), (172, 7), (140, 7), (100, 12))
    ]
    furo = [(elipse(512, 320, 15, 15), "corta")]
    # O morcego na frente: um contorno vazado em volta dele separa do disco.
    contorno = [
        (f'<path d="{d}" fill="none" stroke="COR" stroke-width="30" stroke-linejoin="round"/>', "corta") for d in bicho
    ]
    volta = [(d, "volta") for d in bicho]
    return [vinil] + bicho, sulcos + furo + contorno + volta + rosto


# --- 7. O emblema com a cabeça de morcego de verdade ---------------------------------------------------------------------


def emblema():
    positivo = par(LAMINA)
    for g in GARRAS:
        positivo += par(g)
    # A cabeça grande, enchendo o vão entre as lâminas como a máscara de demônio enchia.
    cab, rosto = cabeca(512, 404, 1.1)
    positivo += cab + [elipse(512, 552, 58, 78), sim([(512, 672), (458, 642), (458, 676), (512, 738)])]
    separacoes = [traco("M466 496 C458 532 460 570 474 600", 10), traco("M558 496 C566 532 564 570 550 600", 10)]
    return positivo, rosto + separacoes


DESENHOS = {
    "frente": de_frente,
    "erguido": erguido,
    "pendurado": pendurado,
    "cabeca": so_cabeca,
    "voo": voo,
    "disco": disco,
    "emblema": emblema,
}


def main():
    caminho, largura_nome = nome_forte()
    for nome, fazer in DESENHOS.items():
        positivo, mascara = fazer()
        caixa = caixa_de(positivo)
        x0, y0, x1, y1 = caixa
        prop = (x1 - x0) / (y1 - y0)
        larg = 860 if prop >= 1 else 860 * prop

        def marca(id_, cor):
            return desenho(id_, cor, positivo, mascara)

        for sufixo, cor in (("", PRETO), ("-branco", BRANCO)):
            gravar(f"serio/{nome}{sufixo}.svg", svg(colocar(marca(f"{nome}{sufixo}", cor), caixa, 512, 512, larg)))
        icone = squircle(CARVAO) + colocar(marca(f"i-{nome}", BRANCO), caixa, 512, 512, larg * 0.82)
        gravar(f"serio/icone-{nome}.svg", svg(icone))
        # A logo empilhada, como a da linha sombria: as marcas com a mesma área pesam igual sobre o nome.
        marca_h = min((460 * 460 / prop) ** 0.5, 520)
        marca_w = marca_h * prop
        w = max(largura_nome, marca_w) + 80
        h = marca_h + 60 + 240 + 40
        for sufixo, cor in (("", PRETO), ("-branco", BRANCO)):
            conteudo = colocar(marca(f"l-{nome}{sufixo}", cor), caixa, w / 2, 40 + marca_h / 2, marca_w) + (
                f'<path transform="translate({(w - largura_nome) / 2:g} {40 + marca_h + 60:g})" d="{caminho}" '
                f'fill="{cor}"/>'
            )
            gravar(f"serio/logo-{nome}{sufixo}.svg", svg(conteudo, w=w, h=h))
        print(f"{nome:10s} caixa={caixa}")


if __name__ == "__main__":
    main()
