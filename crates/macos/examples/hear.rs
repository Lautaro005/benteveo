//! Qué se entiende de unos `.wav` y dónde se corta cada frase, con el mismo camino que el micrófono.
//! `cargo run -p benteveo-macos --example hear -- carpeta parte-del-nombre-del-modelo [es,en] [ms de silencio alrededor]`
use benteveo_core::{
    i18n::locale,
    models::{Client, Kind, Server},
    voice::{Moment, RATE, Turns, clean, half, mend, unwav},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let c = Client::new();
    let all = c.models(&Server::new(Kind::Llama)).await?;
    let m = all.iter().find(|m| m.id.to_lowercase().contains(&a[2].to_lowercase())).expect("modelo").clone();
    let langs: Vec<_> = a.get(3).map_or("es,en,pt", String::as_str).split(',').map(locale).collect();
    let pad = vec![0.0; a.get(4).map_or(0, |x| x.parse::<usize>().expect("milisegundos")) * RATE as usize / 1000];
    let names = benteveo_macos::apps::Index::scan().spoken();
    let mut files: Vec<_> = std::fs::read_dir(&a[1])?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    files.sort();
    for p in files {
        let (audio, rate) = unwav(&std::fs::read(&p)?).expect("wav de 16 bits");
        assert_eq!(rate, RATE);
        let (mut turns, mut parts) = (Turns::default(), vec![]);
        turns.push(&[audio, vec![0.0; RATE as usize * 2]].concat(), &mut |m, phrase| {
            if m == Moment::Ended {
                parts.push(phrase.to_vec());
            }
        });
        let (mut out, mut kept): (Vec<String>, Vec<f32>) = (vec![], vec![]);
        for x in &parts {
            kept = [&kept[..], x].concat();
            let Some(t) = clean(&c.hear(&m, &[&pad[..], &kept, &pad].concat(), &langs).await?) else { continue };
            if half(&t, langs[0]) {
                out.push(format!("({t}…)"));
                continue;
            }
            kept.clear();
            out.push(match mend(&t, &names, langs[0]) {
                Some(good) if good != t => format!("{t} → {good}"),
                _ => t,
            });
        }
        println!("{}\t{}\t{}", p.file_stem().unwrap().to_string_lossy(), parts.len(), out.join(" ⏐ "));
    }
    Ok(())
}
