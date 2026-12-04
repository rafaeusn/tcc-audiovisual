//! O cartão para compartilhar um trecho da letra: as linhas grandes, a capa, o título, o artista e o crédito da fonte, num
//! quadrado (1080 × 1080) ou num story (1080 × 1920). É montado como SVG e desenhado pelo `resvg`, com as fontes do app e as
//! do sistema de reserva (para japonês, coreano, chinês). Nada sai do computador.

use base64::Engine;
use resvg::{tiny_skia, usvg};
use std::sync::Arc;

/// A margem dos lados, de cima e de baixo.
const MARGEM: f32 = 96.0;
/// O lado da capa, embaixo.
const LADO_DA_CAPA: f32 = 120.0;
/// O que o pé (capa, título, artista e crédito) ocupa embaixo, com o espaço até as linhas.
const PE: f32 = 276.0;
/// A altura de cada linha, em relação ao tamanho da letra, e o espaço a mais entre duas linhas da letra.
pub(crate) const ALTURA_DA_LINHA: f32 = 1.2;
const ENTRE_LINHAS: f32 = 0.3;
/// O tamanho da letra: começa grande e diminui até caber.
const MAIOR: f32 = 64.0;
const MENOR: f32 = 20.0;
const PASSO: f32 = 4.0;
/// A família das fontes do app (os arquivos de `recursos/fontes`).
const FAMILIA: &str = "Instrument Sans";

/// O formato da imagem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato {
    /// Para uma conversa ou um feed.
    Quadrado,
    /// Para a tela inteira do celular.
    Story,
}

impl Formato {
    pub fn tamanho(self) -> (u32, u32) {
        match self {
            Self::Quadrado => (1080, 1080),
            Self::Story => (1080, 1920),
        }
    }
}

/// A capa da música, em RGBA.
#[derive(Clone, Debug, PartialEq)]
pub struct Capa {
    pub largura: u32,
    pub altura: u32,
    pub rgba: Vec<u8>,
}

/// O que vai no cartão.
#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    pub linhas: Vec<String>,
    pub titulo: String,
    pub artista: String,
    /// "Letra: <fonte>", como as licenças das bases pedem.
    pub credito: String,
    pub capa: Option<Capa>,
    pub formato: Formato,
}

/// As cores do cartão (RGB).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cores {
    pub fundo: [u8; 3],
    pub texto: [u8; 3],
    pub apoio: [u8; 3],
}

/// As fontes: as do app (a primeira mede o texto) e, se pedidas, as do sistema, de reserva para as escritas que as do app
/// não têm.
pub struct Fontes {
    banco: Arc<usvg::fontdb::Database>,
    principal: Vec<u8>,
}

impl Fontes {
    pub fn novas(principais: Vec<Vec<u8>>, sistema: bool) -> Self {
        let mut banco = usvg::fontdb::Database::new();
        // A que mede é a Instrument Sans negrito, venham as fontes em que ordem vierem.
        let principal =
            principais.iter().find(|f| e_a_principal(f)).or(principais.first()).cloned().unwrap_or_default();
        for f in principais {
            banco.load_font_data(f);
        }
        if sistema {
            banco.load_system_fonts();
        }
        Self { banco: Arc::new(banco), principal }
    }

    /// A largura do texto no tamanho dado, pela fonte principal; uma letra que ela não tem conta um quadrado (1 em).
    fn medir(&self, texto: &str, tamanho: f32) -> f32 {
        let Ok(face) = ttf_parser::Face::parse(&self.principal, 0) else {
            return texto.chars().count() as f32 * tamanho * 0.6;
        };
        let por_unidade = tamanho / f32::from(face.units_per_em().max(1));
        texto
            .chars()
            .map(|c| {
                face.glyph_index(c)
                    .and_then(|g| face.glyph_hor_advance(g))
                    .map_or(tamanho, |a| f32::from(a) * por_unidade)
            })
            .sum()
    }
}

/// A fonte é a Instrument Sans negrito (a das linhas do cartão)?
fn e_a_principal(dados: &[u8]) -> bool {
    let Ok(face) = ttf_parser::Face::parse(dados, 0) else { return false };
    let familia = face
        .names()
        .into_iter()
        .any(|n| n.name_id == ttf_parser::name_id::FAMILY && n.to_string().is_some_and(|nome| nome == FAMILIA));
    familia && face.weight() == ttf_parser::Weight::Bold
}

/// A luminância relativa (WCAG) de uma cor.
fn luminancia(c: [u8; 3]) -> f32 {
    let canal = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.039_28 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * canal(c[0]) + 0.7152 * canal(c[1]) + 0.0722 * canal(c[2])
}

/// O contraste entre duas cores (de 1 a 21; texto comum pede 4,5).
pub fn contraste(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (luminancia(a), luminancia(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn misturar(a: [u8; 3], b: [u8; 3], quanto_de_b: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * quanto_de_b).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// As cores: a média da capa, escurecida até o texto branco ler bem (4,5:1) e o de apoio também (3:1). Sem capa, um cinza
/// escuro.
pub fn cores(capa: Option<&Capa>) -> Cores {
    let branco = [255, 255, 255];
    let media = capa.and_then(|c| {
        let (mut soma, mut n) = ([0u64; 3], 0u64);
        for px in c.rgba.as_chunks::<4>().0.iter().step_by(7) {
            for i in 0..3 {
                soma[i] += u64::from(px[i]);
            }
            n += 1;
        }
        (n > 0).then(|| [(soma[0] / n) as u8, (soma[1] / n) as u8, (soma[2] / n) as u8])
    });
    let mut fundo = media.unwrap_or([32, 32, 36]);
    for _ in 0..40 {
        let apoio = misturar(branco, fundo, 0.3);
        if contraste(fundo, branco) >= 4.5 && contraste(fundo, apoio) >= 3.0 {
            break;
        }
        fundo = misturar(fundo, [0, 0, 0], 0.12);
    }
    Cores { fundo, texto: branco, apoio: misturar(branco, fundo, 0.3) }
}

/// Quebra o texto em linhas que cabem em `largura` (por palavra; uma palavra maior que a largura é partida por letra).
pub fn quebrar(texto: &str, largura: f32, medir: impl Fn(&str) -> f32) -> Vec<String> {
    let mut linhas: Vec<String> = Vec::new();
    let mut atual = String::new();
    for palavra in texto.split_whitespace() {
        let junto = if atual.is_empty() { palavra.to_string() } else { format!("{atual} {palavra}") };
        if medir(&junto) <= largura {
            atual = junto;
            continue;
        }
        if !atual.is_empty() {
            linhas.push(std::mem::take(&mut atual));
        }
        if medir(palavra) <= largura {
            atual = palavra.to_string();
            continue;
        }
        // Uma palavra que sozinha não cabe: partida por letra.
        for c in palavra.chars() {
            let mais = format!("{atual}{c}");
            if !atual.is_empty() && medir(&mais) > largura {
                linhas.push(std::mem::take(&mut atual));
                atual.push(c);
            } else {
                atual = mais;
            }
        }
    }
    if !atual.is_empty() {
        linhas.push(atual);
    }
    linhas
}

/// A altura livre para as linhas da letra.
pub(crate) fn area_das_linhas(_formato: Formato, altura: f32) -> f32 {
    altura - MARGEM - PE
}

/// A altura das linhas arrumadas: as vazias são o espaço entre duas linhas da letra.
pub(crate) fn altura_das_linhas(linhas: &[String], tamanho: f32) -> f32 {
    linhas.iter().map(|l| if l.is_empty() { tamanho * ENTRE_LINHAS } else { tamanho * ALTURA_DA_LINHA }).sum()
}

/// As linhas já quebradas (com uma vazia entre as da letra, que vira espaço) e o maior tamanho em que elas cabem.
pub(crate) fn arrumar(p: &Pedido, fontes: &Fontes) -> (Vec<String>, f32) {
    let (largura, altura) = p.formato.tamanho();
    let largura_util = largura as f32 - 2.0 * MARGEM;
    let area = area_das_linhas(p.formato, altura as f32);
    let mut tamanho = MAIOR;
    loop {
        let quebradas: Vec<Vec<String>> = p
            .linhas
            .iter()
            .map(|l| quebrar(l, largura_util, |s| fontes.medir(s, tamanho)))
            .filter(|q| !q.is_empty())
            .collect();
        let linhas = quebradas.join(&String::new());
        if altura_das_linhas(&linhas, tamanho) <= area || tamanho <= MENOR {
            return (linhas, tamanho);
        }
        tamanho = (tamanho - PASSO).max(MENOR);
    }
}

fn escapar(texto: &str) -> String {
    texto.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn rgb(c: [u8; 3]) -> String {
    format!("rgb({},{},{})", c[0], c[1], c[2])
}

/// O SVG do cartão. `linhas` já quebradas; `capa_png`, a capa em PNG e base64.
pub(crate) fn svg(p: &Pedido, linhas: &[String], tamanho: f32, k: &Cores, capa_png: Option<&str>) -> String {
    let (largura, altura) = p.formato.tamanho();
    let (w, h) = (largura as f32, altura as f32);
    let area = area_das_linhas(p.formato, h);
    let bloco = altura_das_linhas(linhas, tamanho);
    // As linhas ficam no meio da área livre.
    let mut y = MARGEM + ((area - bloco) / 2.0).max(0.0) + tamanho;
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{largura}\" height=\"{altura}\" viewBox=\"0 0 {w} {h}\">\
         <rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/>",
        rgb(k.fundo)
    );
    s.push_str(&format!(
        "<text font-family=\"{FAMILIA}\" font-weight=\"700\" font-size=\"{tamanho}\" fill=\"{}\">",
        rgb(k.texto)
    ));
    for l in linhas {
        if l.is_empty() {
            y += tamanho * ENTRE_LINHAS;
            continue;
        }
        s.push_str(&format!("<tspan x=\"{MARGEM}\" y=\"{y:.1}\">{}</tspan>", escapar(l)));
        y += tamanho * ALTURA_DA_LINHA;
    }
    s.push_str("</text>");
    // O pé: a capa, o título e o artista, e o crédito embaixo.
    let topo_do_pe = h - MARGEM - LADO_DA_CAPA - 40.0;
    let mut x_texto = MARGEM;
    if let Some(png) = capa_png {
        s.push_str(&format!(
            "<clipPath id=\"capa\"><rect x=\"{MARGEM}\" y=\"{topo_do_pe}\" width=\"{LADO_DA_CAPA}\" height=\"{LADO_DA_CAPA}\" \
             rx=\"16\"/></clipPath><image clip-path=\"url(#capa)\" x=\"{MARGEM}\" y=\"{topo_do_pe}\" width=\"{LADO_DA_CAPA}\" \
             height=\"{LADO_DA_CAPA}\" preserveAspectRatio=\"xMidYMid slice\" href=\"data:image/png;base64,{png}\"/>"
        ));
        x_texto += LADO_DA_CAPA + 28.0;
    }
    s.push_str(&format!(
        "<text font-family=\"{FAMILIA}\" font-weight=\"700\" font-size=\"40\" fill=\"{}\" x=\"{x_texto}\" y=\"{:.1}\">{}</text>",
        rgb(k.texto),
        topo_do_pe + 52.0,
        escapar(&p.titulo)
    ));
    s.push_str(&format!(
        "<text font-family=\"{FAMILIA}\" font-weight=\"500\" font-size=\"32\" fill=\"{}\" x=\"{x_texto}\" y=\"{:.1}\">{}</text>",
        rgb(k.apoio),
        topo_do_pe + 98.0,
        escapar(&p.artista)
    ));
    s.push_str(&format!(
        "<text font-family=\"{FAMILIA}\" font-weight=\"500\" font-size=\"26\" fill=\"{}\" x=\"{MARGEM}\" y=\"{:.1}\">{}</text>",
        rgb(k.apoio),
        h - 56.0,
        escapar(&p.credito)
    ));
    s.push_str("</svg>");
    s
}

/// A capa em PNG, em base64 (para o SVG).
fn capa_em_png(c: &Capa) -> Option<String> {
    let tamanho = tiny_skia::IntSize::from_wh(c.largura, c.altura)?;
    if c.rgba.len() != (c.largura * c.altura * 4) as usize {
        return None;
    }
    // O tiny-skia guarda as cores já multiplicadas pela opacidade.
    let mut dados = c.rgba.clone();
    for px in dados.as_chunks_mut::<4>().0.iter_mut() {
        let a = u16::from(px[3]);
        for v in &mut px[..3] {
            *v = ((u16::from(*v) * a + 127) / 255) as u8;
        }
    }
    let png = tiny_skia::Pixmap::from_vec(dados, tamanho)?.encode_png().ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(png))
}

/// Desenha o cartão e devolve o PNG.
pub fn desenhar(p: &Pedido, fontes: &Fontes) -> Result<Vec<u8>, String> {
    let (linhas, tamanho) = arrumar(p, fontes);
    let k = cores(p.capa.as_ref());
    let capa = p.capa.as_ref().and_then(capa_em_png);
    let texto = svg(p, &linhas, tamanho, &k, capa.as_deref());
    let opcoes = usvg::Options { fontdb: fontes.banco.clone(), ..Default::default() };
    let arvore = usvg::Tree::from_str(&texto, &opcoes).map_err(|e| format!("o cartão não montou: {e}"))?;
    let (largura, altura) = p.formato.tamanho();
    let mut imagem = tiny_skia::Pixmap::new(largura, altura).ok_or("sem memória para o cartão")?;
    resvg::render(&arvore, tiny_skia::Transform::default(), &mut imagem.as_mut());
    imagem.encode_png().map_err(|e| format!("o PNG não saiu: {e}"))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod testes {
    use super::*;

    const FONTE: &[u8] = include_bytes!("../../../recursos/fontes/InstrumentSans-Bold.ttf");

    fn pedido(formato: Formato, linhas: &[&str]) -> Pedido {
        Pedido {
            linhas: linhas.iter().map(|l| l.to_string()).collect(),
            titulo: "Canção de Teste".into(),
            artista: "Banda Tal".into(),
            credito: "Letra: LRCLIB".into(),
            capa: None,
            formato,
        }
    }

    #[test]
    fn a_negrito_mede_em_qualquer_ordem() {
        let outras = [
            include_bytes!("../../../recursos/fontes/Doto-ExtraBold.ttf").to_vec(),
            include_bytes!("../../../recursos/fontes/InstrumentSans-Medium.ttf").to_vec(),
            include_bytes!("../../../recursos/fontes/InstrumentSans-Titulo.ttf").to_vec(),
        ];
        let mut todas = outras.to_vec();
        todas.push(FONTE.to_vec());
        assert_eq!(Fontes::novas(todas, false).principal, FONTE, "a negrito, mesmo sendo a última");
        assert_eq!(Fontes::novas(outras.to_vec(), false).principal, outras[0], "sem ela, a primeira");
    }

    #[test]
    fn quebra_as_linhas() {
        let medir = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(quebrar("uma frase longa demais aqui", 120.0, medir), vec!["uma frase", "longa demais", "aqui"]);
        let palavra = "a".repeat(60);
        let partes = quebrar(&palavra, 200.0, medir);
        assert!(partes.len() >= 3 && partes.iter().all(|p| medir(p) <= 200.0), "{partes:?}");
        assert!(quebrar("", 100.0, medir).is_empty());
    }

    #[test]
    fn cores_tem_contraste() {
        let capa = |r: u8, g: u8, b: u8| Capa { largura: 2, altura: 2, rgba: [r, g, b, 255].repeat(4) };
        for c in [capa(250, 230, 120), capa(255, 255, 255), capa(0, 0, 0)] {
            let k = cores(Some(&c));
            assert!(contraste(k.fundo, k.texto) >= 4.5, "{k:?}");
            assert!(contraste(k.fundo, k.apoio) >= 3.0, "{k:?}");
        }
        let sem = cores(None);
        assert!(contraste(sem.fundo, sem.texto) >= 4.5);
        assert!(contraste([0, 0, 0], [255, 255, 255]) > 20.0);
    }

    #[test]
    fn svg_escapa_e_tem_tudo() {
        let p = pedido(Formato::Quadrado, &["uma <linha> & mais"]);
        let s = svg(&p, &["uma <linha> & mais".to_string()], 64.0, &cores(None), None);
        assert!(s.contains("uma &lt;linha&gt; &amp; mais"), "{s}");
        assert!(s.contains("Canção de Teste") && s.contains("Banda Tal") && s.contains("Letra: LRCLIB"));
        assert!(s.contains("width=\"1080\"") && s.contains("height=\"1080\""));
    }

    #[test]
    fn desenha_um_png() {
        let fontes = Fontes::novas(vec![FONTE.to_vec()], false);
        for (formato, altura) in [(Formato::Quadrado, 1080), (Formato::Story, 1920)] {
            let png = desenhar(&pedido(formato, &["primeira linha inventada", "segunda linha"]), &fontes).expect("png");
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            let alto = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
            let largo = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
            assert_eq!((largo, alto), (1080, altura));
        }
    }

    #[test]
    fn doze_linhas_longas_cabem() {
        let fontes = Fontes::novas(vec![FONTE.to_vec()], false);
        let longa = "uma linha inventada bem comprida que vai ter que quebrar em duas ou três";
        let p = pedido(Formato::Quadrado, &[longa; 12]);
        let (linhas, tamanho) = arrumar(&p, &fontes);
        assert!(tamanho < 64.0, "{tamanho}");
        let (_, altura) = Formato::Quadrado.tamanho();
        assert!(altura_das_linhas(&linhas, tamanho) <= area_das_linhas(Formato::Quadrado, altura as f32) + 0.5);
        assert_eq!(linhas.iter().filter(|l| l.is_empty()).count(), 11, "um espaço entre cada linha da letra");
    }
}
