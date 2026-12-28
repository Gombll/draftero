//! cargo run --release -p data --example evaluar -- <ruta.sqlite> 16.24 16.23
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [path, now, before] = &a[..] else { return eprintln!("uso: evaluar <base> <parche> <parche anterior>") };
    let db = data::Db::open(path.as_ref()).expect("no pude abrir la base");
    let games = db.lineups(&[now.clone(), before.clone()]).expect("no pude leer partidas");
    println!("{:#?}", engine::evaluate(&games, 0.8));
}
