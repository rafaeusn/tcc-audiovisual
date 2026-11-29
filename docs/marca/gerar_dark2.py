"""A segunda rodada sombria do Resona: propostas novas, ainda "devil" e escuras.

Uso (dentro de docs/marca): python gerar_dark2.py. Grava em dark2/ só as marcas, em branco e em preto: o Rafael quer
separar pelo menos três antes de ver logos e ícones. Das rodadas anteriores ele gostou do emblema (dark/) e do voo
(serio/), então as propostas partem dos dois: a máscara do emblema é a cabeça da casa e o voo ganha a versão sombria.
Desenhos originais.
"""

from gerar import FORMAS, colocar, gravar, svg
from gerar_dark import BRANCO, CABECA_EMBLEMA, OLHO_RAIVA, PRETO, desenho, esp, par, poli, sim, traco
from gerar_serio import caixa_de, elipse, mover

# --- Peças da casa ----------------------------------------------------------------------------------------------------------

# A máscara do emblema (orelhas em chifre, bochechas em ponta, queixo em ponta), centrada em (512, 380).
NARINA_EMBLEMA = [(496, 478), (506, 500), (510, 480)]


def mascara_do_emblema(cx, cy, s):
    """A cabeça do emblema em (cx, cy) na escala s: a forma e os vazados (olhos de raiva e narinas)."""

    def m(d):
        return mover(d, cx - s * 512, cy - s * 380, s)

    forma = m(sim(CABECA_EMBLEMA))
    vazados = [m(poli(p)) for p in (OLHO_RAIVA, esp(OLHO_RAIVA), NARINA_EMBLEMA, esp(NARINA_EMBLEMA))]
    return forma, vazados


# A asa de frente afiada: pulso alto com a garra comprida e recortes fundos entre os dedos.
ASA_AFIADA = (
    "M478 500 C430 430 370 370 300 330 L292 288 L278 336 C220 334 140 352 70 392 "
    "Q156 430 150 548 Q226 508 262 590 Q330 548 372 626 Q424 576 480 604 Z"
)


def morcego_diabo(cx=512, cy=520, s=1.0):
    """O morcego de frente da linha: asas afiadas, corpo em ponta e a máscara do emblema. Devolve (formas, vazados)."""

    def m(d):
        return mover(d, cx - s * 512, cy - s * 520, s)

    cabeca, vazados = mascara_do_emblema(cx, cy + s * (430 - 520), 0.56 * s)
    formas = [m(ASA_AFIADA), m(par(ASA_AFIADA)[1]), m(sim([(512, 470), (474, 500), (466, 570), (512, 660)])), cabeca]
    return formas, vazados


def recorte(d, largura):
    """Um contorno vazado em volta de uma forma (separa uma figura da que está atrás)."""
    return (f'<path d="{d}" fill="none" stroke="COR" stroke-width="{largura}" stroke-linejoin="round"/>', "corta")


# --- 1. O voo sombrio: o voo de que ele gostou, com chifres, garra e asas de recorte fundo -----------------------------------

ASA_VOO_SOMBRIO = (
    "M604 470 C548 362 486 282 420 230 L436 194 L402 222 C324 160 236 146 136 156 "
    "Q262 282 108 386 Q286 424 244 572 Q398 516 520 640 L620 610 Z"
)
LONGE_SOMBRIO = "M676 500 C752 412 838 322 950 240 Q896 330 936 418 Q848 402 834 490 Q766 472 730 566 Z"
CHIFRE_DE_TRAS = "M652 404 C632 350 620 296 606 244 C656 284 690 326 708 372 Z"
CHIFRE_DA_FRENTE = "M702 368 C724 322 754 284 798 252 C796 306 782 354 760 400 Z"
CORPO_VOO, CABECA_VOO = [d for nome, d in FORMAS if nome == "corpo"]


def voo_sombrio():
    positivo = [ASA_VOO_SOMBRIO, LONGE_SOMBRIO, CORPO_VOO, CABECA_VOO, CHIFRE_DE_TRAS, CHIFRE_DA_FRENTE]
    mascara = [
        (poli([(700, 392), (768, 420), (754, 438), (720, 434)]), "corta"),
        traco("M592 486 C612 560 616 636 580 700", 10),
        traco("M706 478 C738 496 748 526 746 556", 9),
    ]
    return positivo, mascara


# --- 2. Mergulho: o morcego vindo para cima de quem olha, as asas erguidas em V atrás da máscara ---------------------------

ASA_MERGULHO = (
    "M476 548 C446 460 400 350 356 268 L352 226 L334 262 C296 216 236 166 164 120 "
    "Q206 214 178 300 Q246 330 252 418 Q322 432 344 516 Q424 520 480 610 Z"
)


def mergulho():
    cabeca, vazados = mascara_do_emblema(512, 560, 0.86)
    positivo = par(ASA_MERGULHO) + [cabeca]
    separacoes = [recorte(cabeca, 14), (cabeca, "volta")]
    return positivo, separacoes + [(d, "corta") for d in vazados]


# --- 3. Capa: o vampiro de gola alta, as asas fechadas como capa ------------------------------------------------------------

CAPA = (
    "M512 470 L404 486 C336 560 304 690 262 840 Q318 770 352 860 Q404 780 444 870 Q480 800 512 856 "
    "Q544 800 580 870 Q620 780 672 860 Q706 770 762 840 C720 690 688 560 620 486 Z"
)
GOLA = [(456, 522), (300, 222), (418, 356), (478, 470)]


def capa():
    cabeca, vazados = mascara_do_emblema(512, 372, 0.66)
    positivo = [CAPA, poli(GOLA), poli(esp(GOLA)), cabeca]
    mascara = [
        recorte(cabeca, 14), (cabeca, "volta"),
        traco("M512 560 L512 840", 12),
        traco("M436 520 C404 600 392 700 396 800", 9), traco("M588 520 C620 600 632 700 628 800", 9),
    ]
    return positivo, mascara + [(d, "corta") for d in vazados]


# --- 4. Gótico: a janela ogival com o mergulho vazado, como um vitral ------------------------------------------------------

ARCO = "M262 790 L262 470 A380 380 0 0 1 512 113 A380 380 0 0 1 762 470 L762 790 Z"


def gotico():
    s, dx, dy = 0.48, 512 - 0.48 * 512, 470 - 0.48 * 416

    def m(d):
        return mover(d, dx, dy, s)

    cabeca, vazados = mascara_do_emblema(512, 560, 0.86)
    asas = [m(d) for d in par(ASA_MERGULHO)]
    cabeca = m(cabeca)
    # Vazado, o morcego inverte: o vão entre a cabeça e as asas e o rosto voltam cheios.
    contorno = f'<path d="{cabeca}" fill="none" stroke="COR" stroke-width="7" stroke-linejoin="round"/>'
    mascara = [(d, "corta") for d in asas] + [(contorno, "volta"), (cabeca, "corta")]
    mascara += [(m(d), "volta") for d in vazados]
    return [ARCO], mascara


# --- 5. Crescente: a lua em foice, e o voo sombrio saindo dela ---------------------------------------------------------------


def crescente():
    voo, detalhes = voo_sombrio()
    s, dx, dy = 0.7, 232, 40

    def m(d):
        return mover(d, dx, dy, s)

    bicho = [m(d) for d in voo]
    lua = elipse(470, 540, 360, 360)
    mascara = [(elipse(600, 430, 300, 300), "corta")]
    mascara += [recorte(d, 26) for d in bicho] + [(d, "volta") for d in bicho]
    for elemento, modo in detalhes:
        if elemento.startswith("<"):
            # Os traços de separação: o caminho entre aspas vai para o lugar novo, e a largura encolhe junto.
            antes = elemento.split('d="')[1].split('"')[0]
            elemento = elemento.replace(antes, m(antes))
            largura = elemento.split('stroke-width="')[1].split('"')[0]
            elemento = elemento.replace(f'stroke-width="{largura}"', f'stroke-width="{float(largura) * s:g}"')
            mascara.append((elemento, modo))
        else:
            mascara.append((m(elemento), modo))
    return [lua] + bicho, mascara


# --- 6. Lâminas: asas de foice, cabeça angulosa e corpo em losango (a linha dos emblemas de esports) -------------------------

ASA_LAMINA = (
    "M478 468 C420 382 292 312 76 282 C190 326 264 372 312 424 L290 482 C336 452 380 462 408 496 "
    "L394 556 C432 524 460 530 480 552 Z"
)
CABECA_LAMINA = [(512, 352), (488, 362), (446, 236), (440, 380), (416, 420), (446, 470), (478, 506), (512, 546)]
OLHO_LAMINA = [(450, 410), (502, 432), (496, 446), (462, 442)]


def laminas():
    positivo = par(ASA_LAMINA) + [sim(CABECA_LAMINA), sim([(512, 500), (482, 566), (512, 704)])]
    mascara = [(poli(OLHO_LAMINA), "corta"), (poli(esp(OLHO_LAMINA)), "corta")]
    mascara += [(poli([(504, 470), (512, 492), (520, 470)]), "corta")]
    return positivo, mascara


# --- 7. Serra: a borda da asa é uma onda de picos (o som, afiado), numa peça só, sem palitos -------------------------------

PICOS = [(160, 512), (196, 444), (246, 576), (286, 462), (338, 624), (378, 478), (424, 640), (458, 494)]


def serra():
    asa = "M478 470 C400 398 262 356 90 400 " + " ".join(f"L{x} {y}" for x, y in PICOS) + " L482 590 Z"
    cabeca, vazados = mascara_do_emblema(512, 450, 0.62)
    positivo = par(asa) + [cabeca, sim([(512, 520), (480, 560), (512, 660)])]
    mascara = [recorte(cabeca, 12), (cabeca, "volta")]
    return positivo, mascara + [(d, "corta") for d in vazados]


# --- 8. Origami: o morcego em facetas retas, as dobras como cortes finos ------------------------------------------------------

ASA_ORIGAMI = [(482, 470), (420, 384), (300, 330), (296, 288), (270, 334), (120, 376), (64, 470), (170, 466), (196, 562),
               (290, 520), (326, 612), (408, 560), (440, 640), (484, 604)]
CABECA_ORIGAMI = [(512, 334), (484, 348), (432, 232), (436, 364), (410, 404), (440, 460), (480, 500), (512, 542)]
DOBRAS = ["M300 334 L170 466", "M300 334 L290 520", "M300 334 L408 560", "M420 390 L300 334"]


def origami():
    positivo = [poli(ASA_ORIGAMI), poli(esp(ASA_ORIGAMI)), sim(CABECA_ORIGAMI), sim([(512, 470), (470, 520), (480, 620), (512, 690)])]
    olho = [(446, 400), (500, 424), (494, 438), (458, 436)]
    mascara = [(poli(olho), "corta"), (poli(esp(olho)), "corta")]
    for d in DOBRAS:
        mascara += [traco(d, 10), traco(par(d)[1], 10)]
    mascara += [traco("M470 524 L478 612", 10), traco("M554 524 L546 612", 10)]
    return positivo, mascara


# --- 9. Sigilo: o medalhão de espinhos com o morcego vazado ------------------------------------------------------------------


def estrela(cx, cy, r_fora, r_dentro, pontas):
    import math

    pontos = []
    for i in range(pontas * 2):
        r = r_fora if i % 2 == 0 else r_dentro
        a = math.pi * i / pontas - math.pi / 2
        pontos.append((round(cx + r * math.cos(a), 1), round(cy + r * math.sin(a), 1)))
    return poli(pontos)


def sigilo():
    formas, vazados = morcego_diabo(512, 530, 0.74)
    espinhos = estrela(512, 512, 482, 408, 18)
    mascara = [('<circle cx="512" cy="512" r="388" fill="none" stroke="COR" stroke-width="16"/>', "corta")]
    mascara += [(d, "corta") for d in formas] + [(d, "volta") for d in vazados]
    return [espinhos, elipse(512, 512, 420, 420)], mascara


# --- 10. Tribal: o emblema aberto em voo, três lâminas curvas em cada asa ------------------------------------------------

LAMINAS_TRIBAIS = [
    "M472 468 C410 368 292 280 116 230 C248 318 344 410 404 520 Z",
    "M470 540 C392 470 262 430 96 434 C230 474 338 530 408 600 Z",
    "M476 600 C410 572 300 580 170 640 C286 630 372 650 432 690 Z",
]


def tribal():
    cabeca, vazados = mascara_do_emblema(512, 420, 0.8)
    positivo = [d for lamina in LAMINAS_TRIBAIS for d in par(lamina)]
    positivo += [sim([(512, 520), (486, 560), (480, 640), (512, 790)]), cabeca]
    mascara = [recorte(cabeca, 16), (cabeca, "volta")]
    return positivo, mascara + [(d, "corta") for d in vazados]


DESENHOS = {
    "voo-sombrio": voo_sombrio,
    "mergulho": mergulho,
    "capa": capa,
    "gotico": gotico,
    "crescente": crescente,
    "laminas": laminas,
    "serra": serra,
    "origami": origami,
    "sigilo": sigilo,
    "tribal": tribal,
}


def main():
    for nome, fazer in DESENHOS.items():
        positivo, mascara = fazer()
        caixa = caixa_de(positivo)
        x0, y0, x1, y1 = caixa
        prop = (x1 - x0) / (y1 - y0)
        larg = 860 if prop >= 1 else 860 * prop
        for sufixo, cor in (("", PRETO), ("-branco", BRANCO)):
            marca = desenho(f"{nome}{sufixo}", cor, positivo, mascara)
            gravar(f"dark2/{nome}{sufixo}.svg", svg(colocar(marca, caixa, 512, 512, larg)))
        print(f"{nome:12s} caixa={caixa}")


if __name__ == "__main__":
    main()
