//! Busca a capa de uma música no Deezer como o módulo Discord faz (pela internet):
//! `cargo run -p servicos --example capa -- "Artista" "Título"`.

fn main() {
    let mut a = std::env::args().skip(1);
    let artista = a.next().unwrap_or_default();
    let titulo = a.next().unwrap_or_default();
    let faixa = servicos::Faixa { titulo, artista, album: String::new() };
    let mut buscador = servicos::capas::Buscador::novo();
    match buscador.buscar(&faixa) {
        Some(capa) => println!("capa: {}\nálbum: {}\nartista: {}", capa.album, capa.nome_do_album, capa.artista),
        None => println!("nenhuma capa"),
    }
}
