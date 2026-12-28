//! Qué app encuentra cada nombre dicho, en esta Mac. `cargo run -p benteveo-macos --example names`
use benteveo_macos::apps::Index;
fn main() {
    let ix = Index::scan();
    let (mut ok, mut n) = (0, 0);
    for l in include_str!("names.txt").lines().filter(|l| !l.trim().is_empty()) {
        let (q, want) = l.split_once('=').expect("nombre=bundle");
        let got = ix.find(q.trim()).map(|a| a.bundle).unwrap_or("-".into());
        let good = got == want.trim();
        n += 1;
        ok += good as u32;
        if !good {
            println!("MAL {q} → {got} (era {want})");
        }
    }
    println!("{ok}/{n}");
}
