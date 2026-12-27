//! Tiempos de cada etapa. Se guardan en una línea JSON por tarea, solo en esta computadora.
//! Nunca se guarda el texto de la pantalla.

use serde::Serialize;
use std::{io::Write, path::PathBuf, sync::Mutex, time::Instant};

#[derive(Clone, Debug, Serialize)]
pub struct Span {
    pub name: &'static str,
    /// Milisegundos desde el pedido.
    pub at: f64,
    pub ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<serde_json::Value>,
}

pub struct Ledger {
    pub t0: Instant,
    spans: Mutex<Vec<Span>>,
}

fn ms(d: std::time::Duration) -> f64 {
    (d.as_secs_f64() * 10_000.0).round() / 10.0
}

impl Ledger {
    pub fn new(t0: Instant) -> Self {
        Self { t0, spans: Mutex::new(Vec::new()) }
    }
    pub fn span(&self, name: &'static str, from: Instant, info: Option<serde_json::Value>) {
        let s = Span { name, at: ms(from.saturating_duration_since(self.t0)), ms: ms(from.elapsed()), info };
        self.spans.lock().unwrap().push(s);
    }
    /// Marca un momento, una sola vez por tarea.
    pub fn mark(&self, name: &'static str) {
        let mut v = self.spans.lock().unwrap();
        if v.iter().all(|s| s.name != name) {
            v.push(Span { name, at: ms(self.t0.elapsed()), ms: 0.0, info: None });
        }
    }
    pub fn at(&self, name: &str) -> Option<f64> {
        self.spans.lock().unwrap().iter().find(|s| s.name == name).map(|s| s.at)
    }
    pub fn elapsed(&self) -> f64 {
        ms(self.t0.elapsed())
    }
    pub fn spans(&self) -> Vec<Span> {
        self.spans.lock().unwrap().clone()
    }
}

/// Agrega una línea al registro.
pub fn append(path: &PathBuf, v: &impl Serialize) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    // De una sola vez: con dos escrituras, dos procesos a la vez cortan la línea al medio.
    f.write_all((serde_json::to_string(v)? + "\n").as_bytes())
}
