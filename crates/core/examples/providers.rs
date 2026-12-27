//! Qué proveedores hay y qué modelos ofrecen. Con un nombre, prueba ese modelo con datos inventados.
//! `cargo run --example providers -- [parte-del-nombre] [audio.wav]`
use benteveo_core::{
    models::{Client, Server, Trouble},
    probe,
};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let c = Client::new();
    let mut found = vec![];
    for s in Server::local().into_iter().chain(Server::cloud()) {
        let from = std::time::Instant::now();
        match c.models(&s).await {
            Ok(l) => {
                println!("{:?} {} modelos, {} ms", s.kind, l.len(), from.elapsed().as_millis());
                for m in &l {
                    println!("   {} | {} | {:?} | {:?}", m.name, m.id, m.skills, m.context);
                }
                found.extend(l);
            }
            Err(e) => println!("{:?} {:?}", s.kind, Trouble::of(&e)),
        }
    }
    let Some(want) = args.first() else { return };
    let voice = args.get(1).and_then(|p| std::fs::read(p).ok());
    for m in found.iter().filter(|m| m.id.to_lowercase().contains(&want.to_lowercase())) {
        let from = std::time::Instant::now();
        println!("\n{:?} {}: {:?} ({} ms)", m.server.kind, m.id, probe::run(&c, m, voice.clone()).await, from.elapsed().as_millis());
        println!("   contexto {:?}", c.window(m).await);
    }
}
