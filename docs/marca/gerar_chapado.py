"""A linha chapada do Resona (uma cor só, como a Apple), com o rosto e as outras poses.

Uso (dentro de docs/marca): python gerar_chapado.py. Grava em chapado/ e usa as peças do gerar.py.
Os detalhes (olho, a separação da cabeça e da asa) são recortes numa máscara: o desenho continua de uma cor e funciona
sobre qualquer fundo.
"""

import re

from gerar import FORMAS, colocar, gravar, nome_em_contornos, squircle, svg

PRETO, BRANCO, CLARO, GRAFITE = "#1D1D1F", "#FFFFFF", "#F5F5F7", "#111113"


def chapado(id_, positivo, cortes, cor, caixa=(0, 0, 1024, 1024)):
    """Um desenho de uma cor (`positivo`) com os recortes vazados (`cortes`, em preto na máscara)."""
    x0, y0, x1, y1 = caixa
    folga = 60
    mascara = (
        f'<mask id="{id_}" maskUnits="userSpaceOnUse" x="{x0 - folga}" y="{y0 - folga}" '
        f'width="{x1 - x0 + 2 * folga}" height="{y1 - y0 + 2 * folga}">'
        f'<rect x="{x0 - folga}" y="{y0 - folga}" width="{x1 - x0 + 2 * folga}" height="{y1 - y0 + 2 * folga}" fill="#fff"/>'
        f"{cortes}</mask>"
    )
    # Um traço da mesma cor esconde as emendas do antisserrilhado entre as peças.
    grupo = f'<g mask="url(#{id_})" fill="{cor}" stroke="{cor}" stroke-width="8" stroke-linejoin="round">{positivo}</g>'
    return f"<defs>{mascara}</defs>{grupo}"


def linha_cortada(d, largura=12):
    return f'<path d="{d}" fill="none" stroke="#000" stroke-width="{largura}" stroke-linecap="round"/>'


# --- 1. Em voo, com rosto ---------------------------------------------------------------------------------------------

CAIXA_VOO = (120, 164, 944, 712)


def voo(id_, cor):
    positivo = "".join(f'<path d="{d}"/>' for nome, d in FORMAS if nome != "sombra")
    cortes = (
        # O olho, amendoado e um pouco maior; a separação da asa da frente e a da asa de trás com o corpo. (O corte do
        # pescoço saiu: lia como um sorriso.)
        '<ellipse cx="732" cy="418" rx="16" ry="12" fill="#000"/>'
        + linha_cortada("M592 486 C612 560 616 636 580 700", 10)
        + linha_cortada("M706 478 C738 496 748 526 746 556", 9)
    )
    return chapado(id_, positivo, cortes, cor, CAIXA_VOO)


# --- 2. De frente, asas abertas -----------------------------------------------------------------------------------------

CAIXA_FRENTE = (110, 290, 914, 650)


def _espelho(d):
    """Espelha um caminho de comandos absolutos M/C/Q/L/Z em torno de x = 512."""
    resultado, par = [], 0
    for parte in re.findall(r"[A-Za-z]|-?\d+(?:\.\d+)?", d):
        if parte.isalpha():
            resultado.append(parte)
            par = 0
            continue
        valor = float(parte)
        resultado.append(f"{1024 - valor:g}" if par % 2 == 0 else f"{valor:g}")
        par += 1
    return " ".join(resultado)


ASA_FRENTE = (
    "M478 478 C430 430 386 392 330 362 C256 362 178 384 110 424 "
    "Q168 466 188 538 Q248 514 292 596 Q356 556 430 620 L486 560 Z"
)
ORELHA_FRENTE = "M458 404 C448 362 444 326 448 296 C474 318 494 344 506 374 Z"


def frente(id_, cor):
    positivo = (
        f'<path d="{ASA_FRENTE}"/><path d="{_espelho(ASA_FRENTE)}"/>'
        f'<path d="{ORELHA_FRENTE}"/><path d="{_espelho(ORELHA_FRENTE)}"/>'
        '<ellipse cx="512" cy="548" rx="60" ry="104"/><circle cx="512" cy="432" r="68"/>'
    )
    cortes = (
        '<ellipse cx="488" cy="430" rx="10" ry="12" fill="#000"/><ellipse cx="536" cy="430" rx="10" ry="12" fill="#000"/>'
        + caninos(512, 466, 0.55)
        + linha_cortada("M470 496 C462 544 466 592 486 626", 9)
        + linha_cortada("M554 496 C562 544 558 592 538 626", 9)
    )
    return chapado(id_, positivo, cortes, cor, CAIXA_FRENTE)


def caninos(cx, y, escala=1.0):
    """Os dois caninos vazados, apontando para baixo a partir de y: o traço que diz "morcego" (e não gato ou coelho)."""
    a, h, vao = 14 * escala, 30 * escala, 12 * escala
    return "".join(
        f'<path d="M{x - a:g} {y:g} L{x + a:g} {y:g} L{x:g} {y + h:g} Z" fill="#000"/>' for x in (cx - vao - a, cx + vao + a)
    )


def nariz(cx, y, escala=1.0):
    a, h = 13 * escala, 12 * escala
    return f'<path d="M{cx - a:g} {y:g} L{cx + a:g} {y:g} L{cx:g} {y + h:g} Z" fill="#000"/>'


# --- 3. Pendurado, enrolado nas asas -------------------------------------------------------------------------------------

CAIXA_PENDURADO = (300, 280, 724, 880)


def pendurado(id_, cor):
    positivo = (
        '<rect x="300" y="282" width="424" height="18" rx="9"/>'
        '<path d="M488 300 C484 320 486 338 494 354 L506 354 C500 338 500 320 504 300 Z"/>'
        '<path d="M536 300 C540 320 538 338 530 354 L518 354 C524 338 524 320 520 300 Z"/>'
        # O casulo das asas, mais largo em cima; a cabeça embaixo, com as orelhas para baixo.
        '<path d="M512 344 C612 344 650 440 640 560 C632 660 584 748 512 770 C440 748 392 660 384 560 C374 440 412 344 512 344 Z"/>'
        # As orelhas, largas, apontando para baixo (ele está de cabeça para baixo).
        '<path d="M462 748 C440 790 430 838 434 884 C470 862 498 830 512 790 Z"/>'
        '<path d="M562 748 C584 790 594 838 590 884 C554 862 526 830 512 790 Z"/>'
    )
    cortes = (
        linha_cortada("M512 376 C502 460 502 560 512 640", 9)
        + linha_cortada("M452 404 C434 476 438 560 466 628", 8)
        + linha_cortada("M572 404 C590 476 586 560 558 628", 8)
        # A separação da cabeça e das asas, e o rosto de cabeça para baixo (caninos para cima).
        + linha_cortada("M446 672 C478 694 546 694 578 672", 10)
        + '<ellipse cx="490" cy="726" rx="9" ry="10" fill="#000"/><ellipse cx="534" cy="726" rx="9" ry="10" fill="#000"/>'
        + '<path d="M494 712 L506 712 L500 698 Z" fill="#000"/><path d="M518 712 L530 712 L524 698 Z" fill="#000"/>'
    )
    return chapado(id_, positivo, cortes, cor, CAIXA_PENDURADO)


# --- 4. A cabeça, para ícone ------------------------------------------------------------------------------------------------

CAIXA_CABECA = (214, 196, 810, 800)
# Orelha de morcego: larga na base, abrindo para fora, mais baixa que a de gato ou coelho.
ORELHA_CABECA = "M322 512 C262 432 226 330 222 204 C334 238 430 304 490 384 Z"


def cabeca(id_, cor):
    positivo = f'<circle cx="512" cy="570" r="228"/><path d="{ORELHA_CABECA}"/><path d="{_espelho(ORELHA_CABECA)}"/>'
    cortes = (
        '<ellipse cx="432" cy="562" rx="27" ry="31" fill="#000"/><ellipse cx="592" cy="562" rx="27" ry="31" fill="#000"/>'
        + nariz(512, 630)
        + caninos(512, 676)
        # A dobra de dentro da orelha.
        + linha_cortada("M318 448 C286 392 266 330 262 268", 11)
        + linha_cortada("M706 448 C738 392 758 330 762 268", 11)
    )
    return chapado(id_, positivo, cortes, cor, CAIXA_CABECA)


# --- 5. Na lua: o morcego em voo vazado num círculo --------------------------------------------------------------------------

CAIXA_LUA = (132, 132, 892, 892)


def lua(id_, cor):
    morcego = "".join(f'<path d="{d}"/>' for nome, d in FORMAS if nome != "sombra")
    vazado = colocar(f'<g fill="#000" stroke="#000" stroke-width="8">{morcego}</g>', CAIXA_VOO, 512, 520, 600)
    return chapado(id_, '<circle cx="512" cy="512" r="380"/>', vazado, cor, CAIXA_LUA)


# --- 6. Ouvindo: a cabeça com as ondas chegando às orelhas (o Modo Escuta) --------------------------------------------------

CAIXA_OUVINDO = (170, 150, 854, 830)


def ouvindo(id_, cor):
    orelha = "M412 606 C372 554 348 486 346 404 C420 426 484 470 522 522 Z"
    cabeca_ = f'<circle cx="512" cy="652" r="150"/><path d="{orelha}"/><path d="{_espelho(orelha)}"/>'
    ondas = "".join(
        f'<path d="M{512 - r * 0.866:g} {652 - r * 0.5:g} A{r} {r} 0 0 1 {512 + r * 0.866:g} {652 - r * 0.5:g}" '
        f'fill="none" stroke-width="{w}" stroke-linecap="round"/>'
        for r, w in ((350, 30), (440, 22))
    )
    cortes = (
        '<ellipse cx="460" cy="646" rx="18" ry="21" fill="#000"/><ellipse cx="564" cy="646" rx="18" ry="21" fill="#000"/>'
        + nariz(512, 690, 0.7)
        + caninos(512, 718, 0.66)
    )
    return chapado(id_, cabeca_ + ondas, cortes, cor, CAIXA_OUVINDO)


POSES = {
    "voo": (voo, CAIXA_VOO),
    "frente": (frente, CAIXA_FRENTE),
    "pendurado": (pendurado, CAIXA_PENDURADO),
    "cabeca": (cabeca, CAIXA_CABECA),
    "lua": (lua, CAIXA_LUA),
    "ouvindo": (ouvindo, CAIXA_OUVINDO),
}


def main():
    caminho, largura_do_nome = nome_em_contornos(altura=300)
    for nome, (desenho, caixa) in POSES.items():
        x0, y0, x1, y1 = caixa
        proporcao = (x1 - x0) / (y1 - y0)
        largura = 860 if proporcao >= 1 else 860 * proporcao
        for sufixo, cor in (("", PRETO), ("-branco", CLARO)):
            gravar(
                f"chapado/{nome}{sufixo}.svg",
                svg(colocar(desenho(f"{nome}{sufixo}", cor), caixa, 512, 512, largura), titulo=f"Resona: {nome}"),
            )
        # O ícone: o desenho claro sobre o grafite.
        icone = squircle(GRAFITE) + colocar(desenho(f"i-{nome}", CLARO), caixa, 512, 512, largura * 0.84)
        gravar(f"chapado/icone-{nome}.svg", svg(icone, titulo=f"Resona: ícone ({nome})"))
        # A logo: a marca na altura do nome, e o nome.
        marca_h = 340
        marca_w = marca_h * proporcao
        vao = 48
        w, h = marca_w + vao + largura_do_nome + 20, marca_h + 40
        base = 20 + marca_h * (0.78 if proporcao >= 1 else 0.82)
        for sufixo, cor in (("", PRETO), ("-branco", CLARO)):
            conteudo = colocar(desenho(f"l-{nome}{sufixo}", cor), caixa, marca_w / 2, 20 + marca_h / 2, marca_w) + (
                f'<path transform="translate({marca_w + vao:g} {base - 300:g})" d="{caminho}" fill="{cor}"/>'
            )
            gravar(f"chapado/logo-{nome}{sufixo}.svg", svg(conteudo, w=w, h=h, titulo="Resona"))
    print("ok", len(POSES))


if __name__ == "__main__":
    main()
