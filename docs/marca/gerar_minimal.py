"""A rodada minimalista do Resona: marcas diretas, como as de app (Firefox, Spotify), com o olhar do voo sombrio.

Uso (dentro de docs/marca): python gerar_minimal.py. Grava em minimal/ só as marcas, em branco e em preto. Pedido de
27/11/2026: as propostas sombrias estavam extravagantes; ele gostou do voo sombrio por ser simples. Regra desta rodada:
uma forma cheia e no máximo dois ou três vazados.
"""

from gerar import colocar, gravar, svg
from gerar_dark import BRANCO, PRETO, desenho, esp, poli, sim
from gerar_dark2 import ASA_VOO_SOMBRIO, CABECA_VOO, CHIFRE_DA_FRENTE, CHIFRE_DE_TRAS, CORPO_VOO, LONGE_SOMBRIO
from gerar_serio import caixa_de, elipse, mover

# --- O rosto: orelhas largas e afiadas, cabeça que fecha em queixo, olhos de pálpebra caída e dois caninos ------------------

# Orelhas em pé viram gato (a primeira passada desta rodada também virou): elas abrem para os lados, em V.
ROSTO = (
    "M512 404 C470 404 430 390 400 370 L196 170 C214 300 252 400 326 462 C300 520 300 600 340 660 "
    "C380 716 446 744 512 748 C578 744 644 716 684 660 C724 600 724 520 698 462 C772 400 810 300 828 170 "
    "L624 370 C594 390 554 404 512 404 Z"
)
OLHO = "M370 520 L484 558 C476 598 400 604 370 520 Z"
CANINO = [(468, 652), (494, 652), (481, 694)]


def olhos(d=OLHO):
    return [d, mover(d, 1024, 0, -1, 1)]


def rosto():
    vazados = olhos() + [poli(CANINO), poli(esp(CANINO))]
    return [ROSTO], [(d, "corta") for d in vazados]


# --- 2. Rosto geométrico: só retas, olhos em fenda -------------------------------------------------------------------------

def rosto_geometrico():
    forma = sim([(512, 404), (400, 370), (196, 170), (326, 462), (300, 590), (400, 700), (512, 748)])
    olho = poli([(366, 522), (490, 562), (480, 592), (392, 582)])
    vazados = olhos(olho) + [poli(CANINO), poli(esp(CANINO))]
    return [forma], [(d, "corta") for d in vazados]


# --- 3. O ícone é a cabeça: um quadrado de cantos redondos com as orelhas nas quinas de cima -----------------------------

def quadrado():
    forma = (
        "M104 130 L384 330 L640 330 L920 130 L846 470 L846 690 C846 794 790 862 686 862 L338 862 "
        "C234 862 178 794 178 690 L178 470 Z"
    )
    olho = "M300 540 L462 600 C452 650 338 656 300 540 Z"
    canino = [(462, 738), (494, 738), (478, 790)]
    vazados = olhos(olho) + [poli(canino), poli(esp(canino))]
    return [forma], [(d, "corta") for d in vazados]


# --- 4. Círculo: o rosto vazado num disco (o disco é também o vinil) --------------------------------------------------------

def circulo():
    s, dx, dy = 0.66, 512 - 0.66 * 512, 530 - 0.66 * 459
    rosto_menor = mover(ROSTO, dx, dy, s)
    vazados = [mover(d, dx, dy, s) for d in olhos() + [poli(CANINO), poli(esp(CANINO))]]
    mascara = [(rosto_menor, "corta")] + [(d, "volta") for d in vazados]
    return [elipse(512, 512, 440, 440)], mascara


# --- 5. O voo sombrio limpo: a silhueta e o olho, sem as linhas de separação -------------------------------------------------

def voo():
    positivo = [ASA_VOO_SOMBRIO, LONGE_SOMBRIO, CORPO_VOO, CABECA_VOO, CHIFRE_DE_TRAS, CHIFRE_DA_FRENTE]
    return positivo, [(poli([(700, 392), (768, 420), (754, 438), (720, 434)]), "corta")]


# --- 6. Asas: o morcego de frente em poucas curvas, dois recortes em cada asa ---------------------------------------------

ASA = "M476 470 C404 392 296 348 104 366 Q182 434 170 548 Q266 500 304 590 Q392 540 480 610 Z"
CORPO = (
    "M512 392 L478 380 L452 286 L428 404 C418 488 446 590 512 650 C578 590 606 488 596 404 "
    "L572 286 L546 380 Z"
)


def asas():
    olho = poli([(462, 440), (504, 456), (500, 470), (472, 468)])
    return [ASA, mover(ASA, 1024, 0, -1, 1), CORPO], [(d, "corta") for d in olhos(olho)]


# --- 7. Espiando: só o alto da cabeça, as orelhas e os olhos, por cima de uma linha ----------------------------------------

def espiando():
    cabeca = (
        "M512 440 C474 440 438 428 410 410 L210 236 C228 360 264 450 330 504 C312 560 306 610 310 650 L714 650 "
        "C718 610 712 560 694 504 C760 450 796 360 814 236 L614 410 C586 428 550 440 512 440 Z"
    )
    linha = "M150 690 L874 690 Q900 690 900 712 Q900 734 874 734 L150 734 Q124 734 124 712 Q124 690 150 690 Z"
    olho = "M372 540 L484 576 C476 612 400 618 372 540 Z"
    return [cabeca, linha], [(d, "corta") for d in olhos(olho)]


# --- 8. Asas em V: o morcego reduzido a um V de asas, as orelhas no meio ----------------------------------------------------

def v():
    asa = "M500 700 C430 560 330 420 120 300 Q210 400 200 470 Q290 470 310 540 Q400 560 430 640 Z"
    meio = mover(ROSTO, 512 - 0.26 * 512, 500 - 0.26 * 459, 0.26)
    return [asa, mover(asa, 1024, 0, -1, 1), meio], []


DESENHOS = {
    "rosto": rosto,
    "rosto-geometrico": rosto_geometrico,
    "quadrado": quadrado,
    "circulo": circulo,
    "voo": voo,
    "asas": asas,
    "espiando": espiando,
    "v": v,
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
            gravar(f"minimal/{nome}{sufixo}.svg", svg(colocar(marca, caixa, 512, 512, larg)))
        print(f"{nome:17s} caixa={caixa}")


if __name__ == "__main__":
    main()
