//! Núcleo de Benteveo: todo lo que no depende del sistema operativo.
//!
//! - `fast`: camino corto sin modelo.
//! - `safety`: qué se bloquea y qué pide confirmación. Lo decide el código, nunca el modelo.
//! - `models`: servidores de modelos y su contexto real.
//! - `cli`: Claude Code y Codex por su programa oficial.
//! - `probe`: qué sabe hacer cada modelo, probado y no supuesto.
//! - `prompt`: pedido con comienzo fijo, para que sirva la caché del servidor.
//! - `agent`: bucle de observar, decidir, actuar y comprobar.
//! - `voice`: cuándo empieza y termina una frase, quién la entiende y cómo se lee una respuesta.
//! - `ledger`: tiempos de cada etapa.
//! - `update`: qué versiones hay publicadas.

pub mod agent;
pub mod cli;
pub mod context;
pub mod draft;
pub mod fast;
pub mod i18n;
pub mod keys;
pub mod ledger;
pub mod memory;
pub mod models;
pub mod probe;
pub mod prompt;
pub mod safety;
pub mod text;
pub mod types;
pub mod update;
pub mod view;
pub mod voice;
