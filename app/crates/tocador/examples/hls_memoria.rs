//! Prova: um HLS aberto (sem cifra) de pedaços fMP4 juntado na memória vira um MP4 que o symphonia decodifica e em que
//! pula. Nada é gravado em disco. Uso: cargo run -p tocador --example hls_memoria -- <endereço do .m3u8>

use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

fn main() {
    let Some(url) = std::env::args().nth(1) else { return };
    let lista = String::from_utf8(tocador::rede::baixar_pequeno(&url, 1 << 20).unwrap_or_default()).unwrap_or_default();
    let mut partes: Vec<String> = Vec::new();
    for linha in lista.lines() {
        if let Some(resto) = linha.strip_prefix("#EXT-X-MAP:URI=\"") {
            partes.push(resto.trim_end_matches('"').to_string());
        } else if !linha.starts_with('#') && !linha.trim().is_empty() {
            partes.push(linha.trim().to_string());
        }
    }
    let mut tudo = Vec::new();
    for p in &partes {
        tudo.extend(tocador::rede::baixar_pequeno(p, 16 << 20).unwrap_or_default());
    }
    println!("{} partes, {} bytes", partes.len(), tudo.len());
    let fluxo = MediaSourceStream::new(Box::new(std::io::Cursor::new(tudo)), Default::default());
    let mut dica = Hint::new();
    dica.with_extension("mp4");
    let sondado = match symphonia::default::get_probe().format(
        &dica,
        fluxo,
        &FormatOptions { enable_gapless: true, ..Default::default() },
        &MetadataOptions::default(),
    ) {
        Ok(s) => s,
        Err(e) => return println!("não abriu: {e}"),
    };
    let mut formato = sondado.format;
    let Some(trilha) = formato.default_track().cloned() else { return println!("sem trilha") };
    let p = &trilha.codec_params;
    println!("codec {:?}, taxa {:?}, quadros {:?}", p.codec, p.sample_rate, p.n_frames);
    let mut pacotes = 0;
    while formato.next_packet().is_ok() {
        pacotes += 1;
    }
    println!("{pacotes} pacotes até o fim");
    match formato.seek(SeekMode::Accurate, SeekTo::Time { time: Time::from(160.0), track_id: Some(trilha.id) }) {
        Ok(s) => println!("pulou para {:?} (quadro {})", s.actual_ts, s.actual_ts),
        Err(e) => println!("não pulou: {e}"),
    }
}
