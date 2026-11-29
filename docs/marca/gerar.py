"""Gera as marcas do Resona em SVG (grade de 1024) e a folha de marca.

Uso (dentro de docs/marca): python gerar.py
O nome é desenhado com a Instrument Sans (OFL, a mesma fonte do app), convertida em contornos.
"""

from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

AQUI = Path(__file__).resolve().parent
FONTE = AQUI.parents[1] / "app" / "recursos" / "fontes" / "InstrumentSans-SemiBold.ttf"

# Paleta: o violeta da marca, um tom escuro para as facetas e o fundo noturno do app.
VIOLETA = "#7357F6"
VIOLETA_ESCURO = "#4B33C9"
VIOLETA_CLARO = "#A895FF"
NOITE = "#0E0B1E"
BRANCO = "#FFFFFF"


def espelho(pontos):
    return [(1024 - x, y) for x, y in pontos]


def poligono(pontos, cor, costura=False):
    """Um polígono. Com `costura`, ganha um traço fino da própria cor: facetas vizinhas não deixam a linha clara do
    antisserrilhado entre elas."""
    p = " ".join(f"{x:g},{y:g}" for x, y in pontos)
    traco = f' stroke="{cor}" stroke-width="3" stroke-linejoin="round"' if costura else ""
    return f'<polygon points="{p}" fill="{cor}"{traco}/>'


# --- Morcego geométrico: facetas em dois tons, em leque a partir do ombro --------------------------------------------

# A asa: o ombro, o punho no alto, a ponta e os três dedos com os recortes entre eles (de fora para dentro).
OMBRO = (448, 392)
BORDA_DA_ASA = [(282, 300), (92, 336), (188, 456), (224, 566), (300, 526), (340, 656), (402, 606), (490, 640)]
# Cabeça e corpo, metade esquerda: o recorte entre as orelhas, a ponta da orelha, a bochecha e o corpo até a cauda.
CORPO = [(512, 330), (450, 226), (436, 340), (452, 474), (486, 652), (512, 722)]


def morcego_geometrico(claro=VIOLETA, escuro=VIOLETA_ESCURO):
    partes = []
    for lado in (False, True):
        pontos = [OMBRO] + BORDA_DA_ASA
        if lado:
            pontos = espelho(pontos)
        ombro, borda = pontos[0], pontos[1:]
        for i in range(len(borda) - 1):
            cor = escuro if i % 2 == 0 else claro
            if lado:
                cor = claro if i % 2 == 0 else escuro
            partes.append(poligono([ombro, borda[i], borda[i + 1]], cor, costura=True))
    # Corpo e cabeça: metade escura, metade clara (a luz vem da direita).
    partes.append(poligono(CORPO, escuro, costura=True))
    partes.append(poligono(espelho(CORPO), claro, costura=True))
    return "\n".join(partes)


def morcego_silhueta(cor):
    """O morcego geométrico numa cor só, como contornos inteiros (sem as emendas das facetas)."""
    asa = [OMBRO] + BORDA_DA_ASA
    corpo = CORPO + list(reversed(espelho(CORPO)))[1:-1]
    return "\n".join([poligono(asa, cor), poligono(espelho(asa), cor), poligono(corpo, cor)])


# --- Morcego equalizador: as asas são barras de som -------------------------------------------------------------------

# De dentro para fora: (topo, base) de cada barra. O topo sobe até a ponta da asa (a borda de ataque); a base alterna
# comprida e curta, que é o recorte entre os dedos.
BARRAS = [(420, 660), (360, 580), (300, 622), (250, 522), (210, 470)]


def morcego_equalizador(cor=VIOLETA, barras=BARRAS, largura=56, passo=84, inicio=110, cabeca=64):
    partes = []
    for k, (topo, base) in enumerate(barras):
        dx = inicio + passo * k
        for cx in (512 - dx, 512 + dx):
            partes.append(
                f'<rect x="{cx - largura / 2:g}" y="{topo}" width="{largura}" height="{base - topo}" '
                f'rx="{largura / 2:g}" fill="{cor}"/>'
            )
    # A cabeça redonda com orelhas pontudas, e o corpo como a barra do meio.
    meia = cabeca * 0.66
    partes.append(f'<rect x="{512 - meia:g}" y="380" width="{2 * meia:g}" height="320" rx="{meia:g}" fill="{cor}"/>')
    partes.append(f'<circle cx="512" cy="384" r="{cabeca}" fill="{cor}"/>')
    orelha = [(512 - cabeca * 0.95, 368), (512 - cabeca * 0.78, 384 - cabeca * 2.1), (512 - cabeca * 0.05, 336)]
    partes.append(poligono(orelha, cor))
    partes.append(poligono(espelho(orelha), cor))
    return "\n".join(partes)


def caixa_do_equalizador(barras=BARRAS, largura=56, passo=84, inicio=110, cabeca=64):
    """(x0, y0, x1, y1) do desenho, para recortar a marca sem sobra."""
    dx = inicio + passo * (len(barras) - 1) + largura / 2
    topo = min(min(t for t, _ in barras), 384 - cabeca * 2.1)
    base = max(max(b for _, b in barras), 700)
    return 512 - dx, topo, 512 + dx, base


# --- R no ícone: o R em traço único com os arcos de ressonância ------------------------------------------------------


def r_ressonante(cor=BRANCO, onda=BRANCO):
    traco = 'fill="none" stroke-linecap="round" stroke-linejoin="round"'
    return "\n".join(
        [
            f'<path d="M396 736 V300 H552 A118 118 0 0 1 552 536 H396" stroke="{cor}" stroke-width="92" {traco}/>',
            f'<path d="M548 536 L668 736" stroke="{cor}" stroke-width="92" {traco}/>',
            f'<path d="M716 296 A214 214 0 0 1 716 540" stroke="{onda}" stroke-width="40" opacity=".9" {traco}/>',
            f'<path d="M790 238 A300 300 0 0 1 790 598" stroke="{onda}" stroke-width="28" opacity=".5" {traco}/>',
        ]
    )


def squircle(cor):
    return f'<rect x="0" y="0" width="1024" height="1024" rx="232" fill="{cor}"/>'


# --- O nome --------------------------------------------------------------------------------------------------------------


def nome_em_contornos(texto="resona", altura=240, espaco=0.0):
    """Devolve (caminho SVG, largura) do texto, com a base em y = altura."""
    fonte = TTFont(FONTE)
    glifos = fonte.getGlyphSet()
    mapa = fonte.getBestCmap()
    upm = fonte["head"].unitsPerEm
    escala = altura / upm
    caneta = SVGPathPen(glifos)
    x = 0.0
    for letra in texto:
        nome = mapa[ord(letra)]
        g = glifos[nome]
        g.draw(TransformPen(caneta, (escala, 0, 0, -escala, x, altura)))
        x += g.width * escala + espaco * altura
    return caneta.getCommands(), x - espaco * altura


def svg(conteudo, w=1024, h=1024, titulo="Resona"):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:g}" role="img">'
        f"<title>{titulo}</title>\n{conteudo}\n</svg>\n"
    )


def gravar(nome, conteudo):
    destino = AQUI / nome
    destino.parent.mkdir(parents=True, exist_ok=True)
    destino.write_text(conteudo, encoding="utf-8")


# --- A marca: o morcego em voo -------------------------------------------------------------------------------------
#
# Curvas suaves e degradê, no espírito do Firefox. A asa da frente são três painéis de membrana (entre os dedos), cada
# um num tom, com uma sombra curta por baixo; o recorte em arcos da borda é o desenho do morcego e lembra ondas se
# espalhando. A asa de trás, menor e mais escura, dá a profundidade. O olho âmbar é o único ponto quente.

DEGRADES = {
    "a1": ((140, 160), (430, 320), ["#FF6EC4", "#C24BF0"]),
    "a2": ((120, 400), (430, 250), ["#A855F7", "#7A5CFA"]),
    "a3": ((250, 600), (600, 300), ["#3B8CFF", "#6C5BFA"]),
    "corpo": ((620, 280), (650, 760), ["#D14CEB", "#5A3AE6"]),
    "longe": ((700, 540), (940, 240), ["#3F2BB8", "#8A4FF0"]),
    "orelha": ((640, 280), (700, 400), ["#FF8AD0", "#D14CEB"]),
}
SOMBRA = "#14082C"
OLHO = "#FFC53D"
PAINEL_2 = "M420 230 C330 300 220 342 120 380 Q272 418 250 560 C304 478 364 378 420 230 Z"
PAINEL_1 = "M420 230 C330 160 240 148 148 164 Q252 282 120 380 C220 342 330 300 420 230 Z"
FORMAS = [
    ("longe", "M676 500 C752 414 836 326 944 246 Q900 332 932 414 Q852 404 832 486 Q768 474 730 566 Z"),
    ("a3", "M604 470 C548 362 486 282 420 230 C364 378 304 478 250 560 Q392 520 520 640 L620 610 Z"),
    ("sombra", PAINEL_2),
    ("a2", PAINEL_2),
    ("sombra", PAINEL_1),
    ("a1", PAINEL_1),
    ("corpo", "M586 468 C662 418 748 468 748 550 C748 640 664 694 572 712 C620 640 614 556 586 468 Z"),
    ("orelha", "M652 404 C640 362 632 322 634 288 C670 314 696 344 710 374 Z"),
    ("orelha", "M700 368 C722 334 748 306 778 290 C780 330 772 368 758 400 Z"),
    ("corpo", "M640 434 C640 386 676 358 714 360 C754 362 778 392 794 430 C776 438 770 466 752 482 C714 512 646 494 640 434 Z"),
]
# A caixa do desenho (x0, y0, x1, y1), para centrar e recortar.
CAIXA_DO_MORCEGO = (120, 164, 944, 712)


# As paletas: cada peça é uma cor chapada ou um degradê ((x1, y1), (x2, y2), [cores]); mais o olho e a sombra entre os
# painéis (cor, opacidade). As cinzas seguem a linha do Cursor (facetas em tons) e da Apple (neutros, sem saturação).
PALETAS = {
    "cor": {**DEGRADES, "olho": OLHO, "sombra": (SOMBRA, 0.38)},
    # Sobre o escuro: a asa de trás é a mais escura (longe), as facetas clareiam para a frente.
    "grafite": {
        "a1": "#F5F5F7", "a2": "#C7C7CC", "a3": "#98989D", "longe": "#4A4A4F",
        "corpo": "#DCDCE0", "orelha": "#FFFFFF", "olho": "#111113", "sombra": ("#000000", 0.32),
    },
    # Sobre o claro: o contrário, a asa de trás é a mais clara.
    "grafite-claro": {
        "a1": "#1D1D1F", "a2": "#3A3A3C", "a3": "#636366", "longe": "#AEAEB2",
        "corpo": "#2C2C2E", "orelha": "#1D1D1F", "olho": "#F5F5F7", "sombra": ("#000000", 0.22),
    },
    # Prata: degradês de branco a cinza, como metal.
    "prata": {
        "a1": ((140, 160), (430, 320), ["#FFFFFF", "#D8D8DC"]),
        "a2": ((120, 400), (430, 250), ["#C9C9CE", "#A5A5AA"]),
        "a3": ((250, 600), (600, 300), ["#7C7C82", "#B8B8BD"]),
        "corpo": ((620, 280), (650, 760), ["#F5F5F7", "#8E8E93"]),
        "longe": ((700, 540), (940, 240), ["#2E2E32", "#6E6E73"]),
        "orelha": ((640, 280), (700, 400), ["#FFFFFF", "#D1D1D6"]),
        "olho": "#0E0E10", "sombra": ("#000000", 0.36),
    },
}


def morcego(prefixo="m", paleta="cor", cor_unica=None, olho=None, linha=None):
    """O morcego em voo, nas coordenadas da caixa. `prefixo` separa os ids dos degradês quando há vários num arquivo.
    `cor_unica` desenha tudo numa cor só (o olho, em `olho`, fica vazado); `linha` = (traço, fundo) desenha só os
    contornos, cada peça cobrindo a de trás (as linhas escondidas somem)."""
    p = PALETAS[paleta]
    partes = []
    asa = [d for nome, d in FORMAS if nome in ("a1", "a2", "a3")]
    cheio = cor_unica is None and linha is None
    if cheio:
        partes.append("<defs>")
        for nome, valor in p.items():
            if nome in ("olho", "sombra") or isinstance(valor, str):
                continue
            (x1, y1), (x2, y2), cores = valor
            paradas = "".join(f'<stop offset="{i / (len(cores) - 1):g}" stop-color="{c}"/>' for i, c in enumerate(cores))
            partes.append(
                f'<linearGradient id="{prefixo}-{nome}" gradientUnits="userSpaceOnUse" '
                f'x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{paradas}</linearGradient>'
            )
        # A sombra entre os painéis fica dentro da asa (deslocada, ela vazaria pela borda num fundo claro).
        recorte = "".join(f'<path d="{d}"/>' for d in asa)
        partes.append(f'<clipPath id="{prefixo}-asa">{recorte}</clipPath>')
        partes.append("</defs>")
    for nome, d in FORMAS:
        if nome == "sombra":
            if cheio:
                cor, opacidade = p["sombra"]
                partes.append(
                    f'<g clip-path="url(#{prefixo}-asa)"><path d="{d}" fill="{cor}" opacity="{opacidade:g}" '
                    f'transform="translate(5 12)"/></g>'
                )
            continue
        if linha:
            traco, fundo = linha
            partes.append(f'<path d="{d}" fill="{fundo}" stroke="{traco}" stroke-width="12" stroke-linejoin="round"/>')
        elif cor_unica:
            # Numa cor só, um traço da mesma cor esconde as emendas do antisserrilhado entre as peças.
            partes.append(f'<path d="{d}" fill="{cor_unica}" stroke="{cor_unica}" stroke-width="8" stroke-linejoin="round"/>')
        else:
            valor = p[nome]
            cor = valor if isinstance(valor, str) else f"url(#{prefixo}-{nome})"
            partes.append(f'<path d="{d}" fill="{cor}" stroke="{cor}" stroke-width="1.5" stroke-linejoin="round"/>')
    if linha:
        cor_do_olho = linha[0]
    elif cor_unica:
        cor_do_olho = olho or NOITE
    else:
        cor_do_olho = p["olho"]
    partes.append(f'<circle cx="730" cy="420" r="{8 if linha else 10}" fill="{cor_do_olho}"/>')
    return "\n".join(partes)


def colocar(conteudo, caixa, cx, cy, largura):
    """Põe um desenho com a sua caixa centrado em (cx, cy), com a largura pedida."""
    x0, y0, x1, y1 = caixa
    escala = largura / (x1 - x0)
    return (
        f'<g transform="translate({cx:g} {cy:g}) scale({escala:.4f}) '
        f'translate({-(x0 + x1) / 2:g} {-(y0 + y1) / 2:g})">{conteudo}</g>'
    )


def main():
    # As três direções da primeira rodada ficam guardadas na exploração.
    geo = f'<g transform="translate(0 38)">{morcego_geometrico()}</g>'
    gravar("exploracao/morcego-geometrico.svg", svg(geo, titulo="Resona: morcego geométrico"))
    x0, y0, x1, y1 = caixa_do_equalizador()
    eq = f'<g transform="translate(0 {512 - (y0 + y1) / 2:g})">{morcego_equalizador()}</g>'
    gravar("exploracao/morcego-equalizador.svg", svg(eq, titulo="Resona: morcego equalizador"))
    gravar("exploracao/r-icone.svg", svg(squircle(VIOLETA) + r_ressonante(), titulo="Resona: R no ícone"))

    caixa = CAIXA_DO_MORCEGO

    def avulso(nome, desenho):
        gravar(nome, svg(colocar(desenho, caixa, 512, 512, 880), titulo="Resona"))

    def icone(nome, fundo, desenho):
        gravar(nome, svg(squircle(fundo) + colocar(desenho, caixa, 512, 520, 860), titulo="Resona: ícone do app"))

    # Em cor: o degradê de rosa a azul.
    avulso("resona-morcego.svg", morcego())
    avulso("resona-morcego-branco.svg", morcego(cor_unica=BRANCO))
    icone("resona-icone.svg", NOITE, morcego())

    # Em cinza e branco: facetas (Cursor), chapado (Apple), prata e linha.
    PRETO, CINZA_CLARO, GRAFITE = "#1D1D1F", "#F5F5F7", "#111113"
    avulso("cinza/morcego-grafite.svg", morcego(paleta="grafite"))
    avulso("cinza/morcego-grafite-claro.svg", morcego(paleta="grafite-claro"))
    avulso("cinza/morcego-prata.svg", morcego(paleta="prata"))
    avulso("cinza/morcego-preto.svg", morcego(cor_unica=PRETO, olho=CINZA_CLARO))
    avulso("cinza/morcego-branco.svg", morcego(cor_unica=CINZA_CLARO, olho=GRAFITE))
    avulso("cinza/morcego-linha.svg", morcego(linha=(PRETO, BRANCO)))
    avulso("cinza/morcego-linha-noite.svg", morcego(linha=(CINZA_CLARO, GRAFITE)))
    icone("cinza/icone-grafite.svg", GRAFITE, morcego(paleta="grafite"))
    icone("cinza/icone-prata.svg", GRAFITE, morcego(paleta="prata"))
    icone("cinza/icone-preto.svg", GRAFITE, morcego(cor_unica=CINZA_CLARO, olho=GRAFITE))
    icone("cinza/icone-branco.svg", CINZA_CLARO, morcego(cor_unica=PRETO, olho=CINZA_CLARO))

    # A logo horizontal: o morcego e o nome em contornos.
    altura_do_nome = 300
    caminho, largura = nome_em_contornos(altura=altura_do_nome)
    marca_w = 540
    marca_h = marca_w * (caixa[3] - caixa[1]) / (caixa[2] - caixa[0])
    vao = 40
    h = marca_h + 40
    w = marca_w + vao + largura + 20
    base_do_nome = 20 + marca_h * 0.76  # a base do nome na altura da barriga do morcego

    def logo(nome, desenho, cor_nome):
        conteudo = colocar(desenho, caixa, marca_w / 2, 20 + marca_h / 2, marca_w) + (
            f'<path transform="translate({marca_w + vao:g} {base_do_nome - altura_do_nome:g})" d="{caminho}" '
            f'fill="{cor_nome}"/>'
        )
        gravar(nome, svg(conteudo, w=w, h=h, titulo="Resona"))

    logo("resona-logo.svg", morcego("logo"), NOITE)
    logo("resona-logo-noite.svg", morcego("logo"), BRANCO)
    logo("cinza/logo-grafite-noite.svg", morcego("logo", paleta="grafite"), CINZA_CLARO)
    logo("cinza/logo-grafite-claro.svg", morcego("logo", paleta="grafite-claro"), PRETO)
    logo("cinza/logo-prata-noite.svg", morcego("logo", paleta="prata"), CINZA_CLARO)
    logo("cinza/logo-preto.svg", morcego(cor_unica=PRETO, olho=BRANCO), PRETO)
    logo("cinza/logo-branco.svg", morcego(cor_unica=CINZA_CLARO, olho=GRAFITE), CINZA_CLARO)
    print("ok", round(w), round(h))


if __name__ == "__main__":
    main()
