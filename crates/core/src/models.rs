//! Todos los modelos por una sola puerta: servidores de esta Mac, APIs de la nube y los programas
//! oficiales de Claude Code y Codex. Las listas de modelos salen siempre del proveedor.

use crate::{cli, context::DENSITY};
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fmt,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Llama,
    LmStudio,
    Ollama,
    /// Servidor compatible con OpenAI elegido por el usuario.
    Custom,
    ClaudeCode,
    Codex,
    Anthropic,
    OpenAi,
    Gemini,
    CheaperInference,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub kind: Kind,
    pub base: String,
    #[serde(default, skip_serializing)]
    pub key: Option<String>,
    /// El programa está en esta compu, pero este modelo corre en la nube de quien lo hace.
    #[serde(default)]
    pub away: bool,
}

const CLAUDE_API: &str = "2026-10-21";

impl Server {
    pub fn new(kind: Kind) -> Server {
        let base = match kind {
            Kind::Llama => "http://127.0.0.1:9931",
            Kind::LmStudio => "http://127.0.0.1:1234",
            Kind::Ollama => "http://127.0.0.1:11434",
            Kind::Custom => "",
            Kind::ClaudeCode => "app:claude-code",
            Kind::Codex => "app:codex",
            Kind::Anthropic => "https://api.anthropic.com",
            Kind::OpenAi => "https://api.openai.com",
            Kind::Gemini => "https://generativelanguage.googleapis.com",
            Kind::CheaperInference => "https://api.cheaperinference.com",
        };
        Server { kind, base: base.into(), key: None, away: false }
    }
    /// El modelo corre en esta compu: lo que se le manda no sale de acá.
    pub fn on_this_mac(&self) -> bool {
        let h = self.base.split("//").nth(1).unwrap_or("");
        !self.away && ["127.0.0.1", "localhost", "[::1]"].iter().any(|x| h.strip_prefix(x).is_some_and(|r| r.is_empty() || r.starts_with([':', '/'])))
    }
    pub fn needs_key(&self) -> bool {
        matches!(self.kind, Kind::Anthropic | Kind::OpenAi | Kind::Gemini | Kind::CheaperInference)
    }
    /// Los que se prueban solos, sin mandar nada afuera.
    pub fn local() -> Vec<Server> {
        [Kind::Llama, Kind::LmStudio, Kind::Ollama].map(Server::new).into()
    }
    pub fn cloud() -> Vec<Server> {
        [Kind::ClaudeCode, Kind::Codex, Kind::Anthropic, Kind::OpenAi, Kind::Gemini, Kind::CheaperInference].map(Server::new).into()
    }
}

/// Qué sabe hacer un modelo. Primero lo que declara; después de probarlo, lo que mostró.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Skills {
    pub sees: bool,
    /// Dice en qué lugar de la imagen está algo.
    pub points: bool,
    pub hears: bool,
    pub speaks: bool,
    pub tools: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Model {
    pub server: Server,
    pub id: String,
    /// Cómo se muestra.
    pub name: String,
    pub skills: Skills,
    pub loaded: bool,
    /// Lo que declara el proveedor, si lo dice.
    pub context: Option<u32>,
}

/// De mejor a peor según la prueba de tareas en una Mac de 16 GB, y cuánta memoria piden.
const MEASURED: &[(&str, u8, u32)] = &[("nemotron-3.5-bolt-e4b", 0, 12), ("minicpm5-2b", 2, 8), ("lfm3-omni-2b", 3, 8)];

/// Qué bajar en una compu con esta memoria, si algo de lo medido entra.
pub fn suggested(gigas: u32) -> Option<&'static str> {
    (gigas >= 12).then_some("NVIDIA Nemotron 3.5 Bolt E4B")
}

impl Model {
    pub fn new(server: Server, id: impl Into<String>) -> Model {
        let id = id.into();
        Model { server, name: short(&id), id, skills: Skills::default(), loaded: false, context: None }
    }
    fn measured(&self) -> Option<&'static (&'static str, u8, u32)> {
        let id = self.id.to_lowercase();
        MEASURED.iter().find(|x| id.contains(x.0))
    }
    /// Para elegir uno cuando el usuario todavía no eligió. Menos es mejor.
    pub fn rank(&self) -> u8 {
        self.measured().map_or(1, |x| x.1)
    }
    /// Pasó la prueba de tareas y entra en una computadora con esta memoria.
    pub fn fits(&self, gigas: u32) -> bool {
        self.measured().is_some_and(|x| x.1 < 3 && x.2 <= gigas)
    }
    pub fn slot(&self) -> String {
        format!("{}|{}", self.server.base, self.id)
    }
}

/// «ggml-org/Qwen3.5-4B-GGUF:Q4_K_M» → «Qwen3.5 4B».
fn short(id: &str) -> String {
    let last = id.rsplit('/').next().unwrap_or(id);
    let (name, tag) = last.split_once(':').unwrap_or((last, ""));
    let name = name.strip_suffix("-GGUF").or(name.strip_suffix("-gguf")).unwrap_or(name).replace(['-', '_'], " ");
    let quant = tag.is_empty() || tag == "latest" || tag.to_uppercase().starts_with(['Q', 'F', 'B', 'I']);
    if quant { name } else { format!("{name} {tag}") }
}

/// Con qué contexto está cargado de verdad.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Window {
    pub tokens: u32,
    /// `false` si el servidor no lo dijo y se usa un valor prudente.
    pub known: bool,
}

pub const PRUDENT_WINDOW: u32 = 4096;

#[derive(Clone, Default)]
pub struct Ask {
    pub system: String,
    pub user: String,
    pub image_jpeg: Option<Vec<u8>>,
    pub audio_wav: Option<Vec<u8>>,
    pub grammar: Option<String>,
    pub schema: Option<Value>,
    pub max_tokens: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Usage {
    pub prompt: u32,
    pub cached: u32,
    pub output: u32,
    pub first_token_ms: f64,
    pub total_ms: f64,
}

/// Por qué no se pudo hablar con un proveedor. La app lo dice en el idioma del usuario.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "why", content = "detail", rename_all = "snake_case")]
pub enum Trouble {
    Offline,
    BadKey,
    /// Sin saldo o pasado del límite de uso.
    Limit,
    NoLogin,
    Missing,
    /// El modelo no quiso contestar.
    Refused,
    Other(String),
}

impl Trouble {
    /// Clave del texto en los archivos de idioma.
    pub fn key(&self) -> &'static str {
        match self {
            Trouble::Offline => "trouble_offline",
            Trouble::BadKey => "trouble_key",
            Trouble::Limit => "trouble_limit",
            Trouble::NoLogin => "trouble_login",
            Trouble::Missing => "trouble_missing",
            Trouble::Refused => "trouble_refused",
            Trouble::Other(_) => "trouble_other",
        }
    }
    pub fn of(e: &anyhow::Error) -> Trouble {
        e.downcast_ref::<Trouble>().cloned().unwrap_or_else(|| {
            if e.chain().any(|c| c.downcast_ref::<reqwest::Error>().is_some_and(|r| r.is_connect() || r.is_timeout())) {
                Trouble::Offline
            } else {
                Trouble::Other(crate::text::clip(&format!("{e:#}"), 140))
            }
        })
    }
}
impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Trouble::Other(t) => f.write_str(t),
            t => f.write_str(t.key()),
        }
    }
}
impl std::error::Error for Trouble {}

/// Qué campos acepta un modelo. Empieza pidiendo todo y saca lo que el servidor rechaza.
#[derive(Clone, Copy, Debug)]
struct Shape {
    /// Lo propio de llama.cpp: gramática, caché y plantilla sin razonamiento.
    extras: bool,
    schema: bool,
    temp: bool,
    /// Lugar en `EFFORT`.
    effort: usize,
    usage: bool,
}
/// De menos a más razonamiento: acá importa contestar rápido.
const EFFORT: [Option<&str>; 4] = [Some("none"), Some("minimal"), Some("low"), None];

impl Shape {
    fn first(k: Kind) -> Shape {
        let here = matches!(k, Kind::Llama | Kind::LmStudio | Kind::Ollama | Kind::Custom);
        Shape { extras: matches!(k, Kind::Llama | Kind::Custom), schema: here, temp: here, effort: 0, usage: true }
    }
    /// Saca un campo según de qué se quejó el servidor. `false` si ya no queda qué sacar.
    fn relax(&mut self, why: &str) -> bool {
        let w = why.to_lowercase();
        let says = |l: &[&str]| l.iter().any(|x| w.contains(x));
        if says(&["effort", "reasoning", "thinking"]) && self.effort < 3 && !(self.extras && says(&["template"])) {
            self.effort += 1;
        } else if says(&["temperature"]) && self.temp {
            self.temp = false;
        } else if says(&["response_format", "schema"]) && self.schema && !self.extras {
            self.schema = false;
        } else if self.extras {
            self.extras = false;
        } else if self.schema || self.effort < 3 || self.usage || self.temp {
            *self = Shape { extras: false, schema: false, temp: false, effort: 3, usage: false };
        } else {
            return false;
        }
        true
    }
}

pub struct Client {
    pub(crate) http: reqwest::Client,
    /// Lo que se aprendió de cada modelo, para no volver a mandar lo que rechaza.
    shapes: Mutex<HashMap<String, Shape>>,
    /// Contexto que informó el proveedor al contestar.
    windows: Mutex<HashMap<String, u32>>,
    /// Letras por token, medidas con lo que contó cada servidor.
    densities: Mutex<HashMap<String, f32>>,
    pub(crate) cli: cli::Programs,
    /// Cuánto se espera en silencio: hasta que empieza a contestar (puede estar cargándose) y entre pedazo y pedazo.
    pub patience: (Duration, Duration),
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .pool_idle_timeout(Duration::from_secs(300))
            .tcp_nodelay(true)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .expect("cliente HTTP");
        Self { http, shapes: Mutex::default(), windows: Mutex::default(), densities: Mutex::default(), cli: cli::Programs::default(), patience: (Duration::from_secs(60), Duration::from_secs(45)) }
    }

    /// Cierra los programas que esperaban un pedido.
    pub async fn rest(&self) {
        self.cli.rest().await;
    }

    pub(crate) fn auth(&self, r: reqwest::RequestBuilder, s: &Server) -> reqwest::RequestBuilder {
        let r = if s.kind == Kind::Anthropic { r.header("anthropic-version", CLAUDE_API) } else { r };
        match (&s.key, s.kind) {
            (Some(k), Kind::Anthropic) => r.header("x-api-key", k),
            (Some(k), _) => r.bearer_auth(k),
            _ => r,
        }
    }

    pub(crate) async fn get(&self, s: &Server, path: &str, wait: Duration) -> Result<Value> {
        let mut r = self.http.get(format!("{}{path}", s.base)).timeout(wait);
        r = match (&s.key, s.kind) {
            // La lista de Gemini usa su propio encabezado.
            (Some(k), Kind::Gemini) => r.header("x-goog-api-key", k),
            _ => self.auth(r, s),
        };
        let r = r.send().await?;
        let code = r.status().as_u16();
        if !r.status().is_success() {
            return Err(trouble(code, &r.text().await.unwrap_or_default()).into());
        }
        Ok(r.json().await?)
    }

    /// Modelos de todos los servidores que respondan, sin listas fijas.
    pub async fn discover(&self, servers: &[Server]) -> Vec<Model> {
        let mut all = Vec::new();
        // En orden: son locales y uno apagado rechaza la conexión al instante.
        for s in servers {
            all.extend(self.models(s).await.unwrap_or_default());
        }
        all
    }

    pub async fn models(&self, s: &Server) -> Result<Vec<Model>> {
        if s.needs_key() && s.key.is_none() {
            return Err(Trouble::BadKey.into());
        }
        let quick = Duration::from_secs(2);
        let far = Duration::from_secs(12);
        match s.kind {
            Kind::ClaudeCode => self.cli.claude_models(s).await,
            Kind::Codex => self.cli.codex_models(s).await,
            Kind::Anthropic => Ok(claude_list(s, &self.get(s, "/v1/models?limit=1000", far).await?)),
            Kind::Gemini => Ok(gemini_list(s, &self.get(s, "/v1beta/models?pageSize=1000", far).await?)),
            Kind::Ollama => Ok(ollama_list(s, &self.get(s, "/api/tags", quick).await?)),
            Kind::LmStudio => match self.get(s, "/api/v0/models", quick).await {
                Ok(v) => Ok(open_list(s, &v)),
                Err(_) => Ok(open_list(s, &self.get(s, "/v1/models", quick).await?)),
            },
            Kind::Llama => Ok(open_list(s, &self.get(s, "/v1/models", quick).await?)),
            _ => Ok(open_list(s, &self.get(s, "/v1/models", far).await?)),
        }
    }

    /// Contexto real, sin forzar la carga del modelo.
    pub async fn window(&self, m: &Model) -> Window {
        let t = Duration::from_secs(2);
        let read = match m.server.kind {
            Kind::Llama | Kind::Custom => {
                self.get(&m.server, &format!("/props?model={}&autoload=false", url_part(&m.id)), t).await.ok().and_then(|v| v["default_generation_settings"]["n_ctx"].as_u64())
            }
            Kind::Ollama => self
                .get(&m.server, "/api/ps", t)
                .await
                .ok()
                .and_then(|v| v["models"].as_array()?.iter().find(|x| x["name"] == m.id.as_str() || x["model"] == m.id.as_str())?["context_length"].as_u64()),
            Kind::LmStudio => self.get(&m.server, &format!("/api/v0/models/{}", m.id), t).await.ok().and_then(|v| v["loaded_context_length"].as_u64()),
            _ => self.windows.lock().unwrap().get(&m.slot()).copied().or(m.context).map(u64::from),
        };
        match read.filter(|n| *n > 0) {
            Some(n) => Window { tokens: n as u32, known: true },
            None => Window { tokens: PRUDENT_WINDOW, known: false },
        }
    }

    /// Cuántas letras entran en un token de este modelo.
    pub fn density(&self, m: &Model) -> f32 {
        self.densities.lock().unwrap().get(&m.slot()).map_or(DENSITY, |d| (d * 10.0).floor() / 10.0)
    }

    /// Si rinde menos de lo que se creía se toma al instante; si rinde más, de a poco.
    fn measured(&self, m: &Model, a: &Ask, u: &Usage) {
        let letters = a.system.len() + a.user.len();
        if u.prompt < 200 || a.image_jpeg.is_some() || a.audio_wav.is_some() {
            return;
        }
        let now = (letters as f32 / u.prompt as f32).clamp(1.0, 5.0);
        let mut d = self.densities.lock().unwrap();
        let old = d.get(&m.slot()).copied().unwrap_or(now);
        d.insert(m.slot(), if now < old { now } else { old * 0.8 + now * 0.2 });
    }

    /// Deja listo el modelo. En esta Mac lee la parte fija del pedido, con los menús de la app de
    /// adelante; a uno de afuera no se le manda nada.
    pub async fn warm(&self, m: &Model, system: &str, head: &str) -> Result<Usage> {
        match m.server.kind {
            Kind::ClaudeCode => self.cli.claude_ready(m, system).await.map(|_| Usage::default()),
            Kind::Codex => self.cli.codex_ready(m, system).await.map(|_| Usage::default()),
            _ if !m.server.on_this_mac() => Ok(Usage::default()),
            _ => self.ask(m, &Ask { system: system.into(), user: head.into(), max_tokens: 1, ..Default::default() }, |_| ()).await.map(|x| x.1),
        }
    }

    fn body(&self, m: &Model, a: &Ask, k: Shape) -> Value {
        let mut parts = Vec::new();
        if let Some(j) = &a.image_jpeg {
            parts.push(json!({"type":"image_url","image_url":{"url":format!("data:image/jpeg;base64,{}", base64(j))}}));
        }
        if let Some(w) = &a.audio_wav {
            parts.push(json!({"type":"input_audio","input_audio":{"data":base64(w),"format":"wav"}}));
        }
        let content = if parts.is_empty() {
            json!(a.user)
        } else {
            if !a.user.is_empty() {
                parts.push(json!({"type":"text","text":a.user}));
            }
            json!(parts)
        };
        let mut b = json!({"model": m.id, "stream": true, "messages": [{"role":"system","content":a.system},{"role":"user","content":content}]});
        // Afuera, lo que el modelo razona también cuenta dentro del tope.
        if m.server.needs_key() {
            b[if m.server.kind == Kind::OpenAi { "max_completion_tokens" } else { "max_tokens" }] = json!(a.max_tokens + 3000);
        } else {
            b["max_tokens"] = json!(a.max_tokens);
        }
        if k.temp {
            b["temperature"] = json!(0);
        }
        if k.usage {
            b["stream_options"] = json!({"include_usage": true});
        }
        if let Some(e) = EFFORT[k.effort] {
            b["reasoning_effort"] = json!(e);
        }
        if k.extras {
            b["chat_template_kwargs"] = json!({"enable_thinking": false});
            b["cache_prompt"] = json!(true);
            if let Some(g) = &a.grammar {
                b["grammar"] = json!(g);
                return b;
            }
        }
        if let (Some(s), true) = (&a.schema, k.schema) {
            b["response_format"] = json!({"type":"json_schema","json_schema":{"name":"steps","strict":true,"schema":s}});
        }
        b
    }

    /// Un pedido a la API de mensajes de Anthropic. El esfuerzo va en el mínimo.
    fn claude_body(&self, m: &Model, a: &Ask, k: Shape) -> Value {
        let mut parts = Vec::new();
        if let Some(j) = &a.image_jpeg {
            parts.push(json!({"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":base64(j)}}));
        }
        parts.push(json!({"type":"text","text":a.user}));
        let mut b = json!({
            "model": m.id, "stream": true, "max_tokens": a.max_tokens + 3000,
            "system": [{"type":"text","text":a.system,"cache_control":{"type":"ephemeral"}}],
            "messages": [{"role":"user","content":parts}],
        });
        if k.effort < 2 {
            b["output_config"] = json!({"effort": "low"});
        }
        if k.effort == 0 {
            b["thinking"] = json!({"type": "disabled"});
        }
        b
    }

    /// Pide una respuesta en streaming. `on` recibe todo el texto acumulado.
    /// Si se descarta este futuro, se corta la conexión y el servidor deja de generar.
    pub async fn ask(&self, m: &Model, a: &Ask, mut on: impl FnMut(&str) + Send) -> Result<(String, Usage)> {
        let start = Instant::now();
        match m.server.kind {
            Kind::ClaudeCode | Kind::Codex => {
                let (out, u, window) = if m.server.kind == Kind::Codex { self.cli.codex_ask(m, a, &mut on).await? } else { self.cli.claude_ask(m, a, &mut on).await? };
                if let Some(w) = window {
                    self.windows.lock().unwrap().insert(m.slot(), w);
                }
                return Ok((out, u));
            }
            _ => {}
        }
        let claude = m.server.kind == Kind::Anthropic;
        let path = match m.server.kind {
            Kind::Anthropic => "/v1/messages",
            Kind::Gemini => "/v1beta/openai/chat/completions",
            _ => "/v1/chat/completions",
        };
        let slot = m.slot();
        let mut shape = self.shapes.lock().unwrap().get(&slot).copied().unwrap_or(Shape::first(m.server.kind));
        let mut r = loop {
            let body = if claude { self.claude_body(m, a, shape) } else { self.body(m, a, shape) };
            let sent = self.auth(self.http.post(format!("{}{path}", m.server.base)), &m.server).json(&body).send();
            let r = tokio::time::timeout(self.patience.0, sent).await.map_err(|_| Trouble::Offline)??;
            if r.status().is_success() {
                break r;
            }
            let (code, text) = (r.status().as_u16(), r.text().await.unwrap_or_default());
            if (code == 400 || code == 422) && shape.relax(&text) {
                self.shapes.lock().unwrap().insert(slot.clone(), shape);
                continue;
            }
            return Err(trouble(code, &text).into());
        };
        let mut u = Usage::default();
        let (mut out, mut buf) = (String::new(), Vec::<u8>::new());
        while let Some(chunk) = tokio::time::timeout(self.patience.1, r.chunk()).await.map_err(|_| Trouble::Offline)?.context("se cortó la respuesta")? {
            buf.extend_from_slice(&chunk);
            while let Some(i) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=i).collect();
                let Some(data) = line.strip_prefix(b"data:").map(<[u8]>::trim_ascii) else { continue };
                if data == b"[DONE]" {
                    continue;
                }
                let v: Value = serde_json::from_slice(data)?;
                if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
                    bail!(Trouble::Other(crate::text::clip(e["message"].as_str().unwrap_or(&e.to_string()), 140)));
                }
                let t = if claude {
                    if v["delta"]["stop_reason"] == "refusal" {
                        bail!(Trouble::Refused);
                    }
                    claude_usage(&v, &mut u);
                    v["delta"]["text"].as_str()
                } else {
                    read_usage(&v, &mut u);
                    v["choices"][0]["delta"]["content"].as_str()
                };
                if let Some(t) = t.filter(|t| !t.is_empty()) {
                    if out.is_empty() {
                        u.first_token_ms = start.elapsed().as_secs_f64() * 1000.0;
                    }
                    out.push_str(t);
                    on(&out);
                }
            }
        }
        u.total_ms = start.elapsed().as_secs_f64() * 1000.0;
        self.measured(m, a, &u);
        Ok((out, u))
    }

    /// Un pedido suelto y sin streaming, para las pruebas de capacidades.
    pub(crate) async fn raw(&self, s: &Server, body: &Value) -> Result<Value> {
        let path = match s.kind {
            Kind::Anthropic => "/v1/messages",
            Kind::Gemini => "/v1beta/openai/chat/completions",
            _ => "/v1/chat/completions",
        };
        let r = self.auth(self.http.post(format!("{}{path}", s.base)), s).timeout(Duration::from_secs(40)).json(body).send().await?;
        let code = r.status().as_u16();
        if !r.status().is_success() {
            return Err(trouble(code, &r.text().await.unwrap_or_default()).into());
        }
        Ok(r.json().await?)
    }
}

fn trouble(code: u16, text: &str) -> Trouble {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let e = v.get("error").or(v.get(0).and_then(|x| x.get("error"))).unwrap_or(&v);
    let msg = e["message"].as_str().or(e.as_str()).unwrap_or(text);
    let low = msg.to_lowercase();
    match code {
        401 | 403 => Trouble::BadKey,
        400 if low.contains("api key") => Trouble::BadKey,
        402 | 429 => Trouble::Limit,
        400 if low.contains("credit") => Trouble::Limit,
        _ => Trouble::Other(crate::text::clip(&format!("{code}: {msg}"), 140)),
    }
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}
fn holds(v: &Value, what: &str) -> bool {
    v.as_array().is_some_and(|a| a.iter().any(|x| x == what))
}
fn number(v: &Value) -> Option<u32> {
    v.as_u64().filter(|n| *n > 0).map(|n| n.min(u32::MAX as u64) as u32)
}

/// Hay proveedores que listan todo junto y no dicen qué hace cada uno: lo que no conversa se saca por el nombre.
fn chats(id: &str) -> bool {
    const NOT: &[&str] = &["embed", "whisper", "tts", "dall-e", "moderation", "transcribe", "realtime", "rerank", "sora", "image", "audio", "veo", "imagen", "davinci", "babbage", "live", "aqa"];
    let id = id.to_lowercase();
    !NOT.iter().any(|x| id.contains(x))
}

/// La forma de OpenAI, con lo que agregan la app Llama, LM Studio y CheaperInference.
fn open_list(s: &Server, v: &Value) -> Vec<Model> {
    list(v, "data")
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str()?;
            let (arch, caps, kind) = (&m["architecture"], &m["capabilities"], m["type"].as_str().unwrap_or(""));
            let says = arch.is_object() || caps.is_object() || caps.is_array() || !kind.is_empty();
            if kind.contains("embed") || (!says && !chats(id)) || id.to_lowercase().contains("embed") {
                return None;
            }
            let ends = &m["supported_endpoints"];
            if ends.as_array().is_some_and(|e| !e.is_empty() && !e.iter().any(|x| x.to_string().contains("chat"))) {
                return None;
            }
            let on = |k: &str| caps[k].as_bool().unwrap_or(false) || holds(caps, k);
            Some(Model {
                skills: Skills {
                    sees: holds(&arch["input_modalities"], "image") || on("vision") || kind == "vlm",
                    hears: holds(&arch["input_modalities"], "audio"),
                    speaks: holds(&arch["output_modalities"], "audio"),
                    tools: on("tools") || on("tool_use") || on("function_calling"),
                    points: false,
                },
                loaded: m["status"]["value"] == "loaded" || m["state"] == "loaded",
                context: number(&m["max_context_length"]).or(number(&m["context_length"])),
                ..Model::new(s.clone(), id)
            })
        })
        .collect()
}

fn ollama_list(s: &Server, v: &Value) -> Vec<Model> {
    list(v, "models")
        .iter()
        .filter_map(|m| {
            let (id, caps) = (m["name"].as_str()?, &m["capabilities"]);
            if caps.is_array() && !holds(caps, "completion") || id.contains("embed") {
                return None;
            }
            // Ollama lista juntos los que bajó y los que corren en sus servidores.
            let away = m["remote_host"].as_str().is_some_and(|h| !h.is_empty()) || id.ends_with("-cloud") || id.ends_with(":cloud");
            let s = Server { away, ..s.clone() };
            Some(Model {
                skills: Skills { sees: holds(caps, "vision"), hears: holds(caps, "audio"), tools: holds(caps, "tools"), ..Default::default() },
                context: number(&m["details"]["context_length"]),
                ..Model::new(s, id)
            })
        })
        .collect()
}

fn claude_list(s: &Server, v: &Value) -> Vec<Model> {
    list(v, "data")
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str()?;
            Some(Model {
                name: m["display_name"].as_str().unwrap_or(id).into(),
                skills: Skills { sees: m["capabilities"]["image_input"]["supported"].as_bool().unwrap_or(true), tools: true, ..Default::default() },
                context: number(&m["max_input_tokens"]),
                ..Model::new(s.clone(), id)
            })
        })
        .collect()
}

fn gemini_list(s: &Server, v: &Value) -> Vec<Model> {
    list(v, "models")
        .iter()
        .filter_map(|m| {
            let id = m["name"].as_str()?.trim_start_matches("models/");
            (holds(&m["supportedGenerationMethods"], "generateContent") && chats(id)).then(|| Model {
                name: m["displayName"].as_str().unwrap_or(id).into(),
                context: number(&m["inputTokenLimit"]),
                ..Model::new(s.clone(), id)
            })
        })
        .collect()
}

fn claude_usage(v: &Value, u: &mut Usage) {
    let (a, b) = (&v["message"]["usage"], &v["usage"]);
    let g = |x: &Value| x.as_u64().unwrap_or(0) as u32;
    if a.is_object() {
        u.cached = g(&a["cache_read_input_tokens"]);
        u.prompt = g(&a["input_tokens"]) + u.cached + g(&a["cache_creation_input_tokens"]);
    }
    if b.is_object() {
        u.output = g(&b["output_tokens"]);
    }
}

fn read_usage(v: &Value, u: &mut Usage) {
    let g = |x: &Value| x.as_u64().map(|n| n as u32);
    if let Some(t) = v.get("timings") {
        u.cached = g(&t["cache_n"]).unwrap_or(0);
        u.prompt = u.cached + g(&t["prompt_n"]).unwrap_or(0);
        u.output = g(&t["predicted_n"]).unwrap_or(0);
    } else if let Some(t) = v.get("usage").filter(|t| t.is_object()) {
        u.prompt = g(&t["prompt_tokens"]).unwrap_or(0);
        u.output = g(&t["completion_tokens"]).unwrap_or(0);
        u.cached = g(&t["prompt_tokens_details"]["cached_tokens"]).unwrap_or(0);
    }
}

pub(crate) fn url_part(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub(crate) fn base64(d: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn base64_y_url() {
        assert_eq!((base64(b"a"), base64(b"ab"), base64(b"abc")), ("YQ==".into(), "YWI=".into(), "YWJj".into()));
        assert_eq!(url_part("org/m:Q4"), "org%2Fm%3AQ4");
    }

    /// Un modelo que acepta el pedido y no contesta nunca no puede dejar una tarea colgada.
    #[tokio::test]
    async fn no_espera_para_siempre() {
        for head in ["", "HTTP/1.1 200 OK\r\nContent-Length: 999\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"{\"}}]}\n\n"] {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", l.local_addr().unwrap());
            tokio::spawn(async move {
                let (mut s, _) = l.accept().await.unwrap();
                let _ = s.read(&mut vec![0; 65536]).await;
                s.write_all(head.as_bytes()).await.unwrap();
                tokio::time::sleep(Duration::from_secs(30)).await;
            });
            let c = Client { patience: (Duration::from_millis(80), Duration::from_millis(80)), ..Client::new() };
            let ask = Ask { user: "u".into(), max_tokens: 9, ..Default::default() };
            let e = c.ask(&Model::new(Server { base, ..Server::new(Kind::Llama) }, "x"), &ask, |_| {}).await.unwrap_err();
            assert_eq!(Trouble::of(&e).key(), "trouble_offline");
        }
    }

    /// Servidor que rechaza los campos especiales la primera vez.
    #[tokio::test]
    async fn se_adapta_si_rechazan_un_campo() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let mut b = vec![0; 65536];
                let n = s.read(&mut b).await.unwrap();
                let ok = !String::from_utf8_lossy(&b[..n]).contains("grammar");
                let body = if ok {
                    "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"do\\\"\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\":[]}\"}}],\"usage\":{\"prompt_tokens\":9,\"completion_tokens\":3}}\n\ndata: [DONE]\n\n"
                } else {
                    "{\"error\":\"unknown field\"}"
                };
                let head = format!("HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if ok { "200 OK" } else { "400 Bad Request" }, body.len());
                s.write_all((head + body).as_bytes()).await.unwrap();
            }
        });
        let m = Model::new(Server { base, ..Server::new(Kind::Llama) }, "x");
        let ask = Ask { system: "s".into(), user: "u".into(), grammar: Some("root ::= \"a\"".into()), max_tokens: 9, ..Default::default() };
        let c = Client::new();
        let mut seen = Vec::new();
        let (out, u) = c.ask(&m, &ask, |t| seen.push(t.to_string())).await.unwrap();
        assert_eq!((out.as_str(), u.prompt, u.output, seen.len()), ("{\"do\":[]}", 9, 3, 2));
    }

    #[test]
    fn nombres_cortos() {
        assert_eq!(short("ggml-org/Qwen3.5-4B-GGUF:Q4_K_M"), "Qwen3.5 4B");
        assert_eq!(short("llama3.2:3b"), "llama3.2 3b");
        assert_eq!(short("gpt-6-luna"), "gpt 6 luna");
    }

    #[test]
    fn lee_las_listas_de_cada_proveedor() {
        let ids = |v: Vec<Model>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();
        let o = open_list(&Server::new(Kind::OpenAi), &json!({"data":[{"id":"gpt-6-luna"},{"id":"text-embedding-3-large"},{"id":"gpt-image-2"},{"id":"whisper-1"}]}));
        assert_eq!(ids(o), ["gpt-6-luna"]);
        let l = open_list(
            &Server::new(Kind::Llama),
            &json!({"data":[{"id":"a/Omni-GGUF:Q8_0","status":{"value":"loaded"},"architecture":{"input_modalities":["text","image","audio"],"output_modalities":["text","audio"]}}]}),
        );
        assert!(l[0].skills.sees && l[0].skills.hears && l[0].skills.speaks && l[0].loaded);
        let g = gemini_list(
            &Server::new(Kind::Gemini),
            &json!({"models":[{"name":"models/gemini-x","displayName":"Gemini X","inputTokenLimit":1048576,"supportedGenerationMethods":["generateContent"]},{"name":"models/embedding-1","supportedGenerationMethods":["embedContent"]}]}),
        );
        assert_eq!((g.len(), g[0].id.as_str(), g[0].name.as_str(), g[0].context), (1, "gemini-x", "Gemini X", Some(1048576)));
        let t = ollama_list(
            &Server::new(Kind::Ollama),
            &json!({"models":[{"name":"nomic-embed-text:latest","capabilities":["embedding"]},{"name":"gemma4:e4b","capabilities":["completion","vision","tools"],"details":{"context_length":131072}}]}),
        );
        assert_eq!((t.len(), t[0].skills.sees, t[0].skills.tools, t[0].context), (1, true, true, Some(131072)));
        // Los que Ollama corre en sus servidores no cuentan como de esta compu, aunque los sirva desde acá.
        let o = ollama_list(
            &Server::new(Kind::Ollama),
            &json!({"models":[{"name":"gemma4:e4b"},{"name":"grande:120b-cloud"},{"name":"otro:cloud"},{"name":"copia","remote_host":"https://ollama.com:443","remote_model":"grande:120b"}]}),
        );
        assert_eq!(o.iter().map(|m| m.server.on_this_mac()).collect::<Vec<_>>(), [true, false, false, false]);
        let kept: Model = serde_json::from_value(serde_json::to_value(&o[1]).unwrap()).unwrap();
        assert!(!kept.server.on_this_mac());
        let c = claude_list(
            &Server::new(Kind::Anthropic),
            &json!({"data":[{"id":"claude-haiku-5-5","display_name":"Claude Haiku 5.5","max_input_tokens":1000000,"capabilities":{"image_input":{"supported":true}}}]}),
        );
        assert_eq!((c[0].name.as_str(), c[0].skills.sees, c[0].context), ("Claude Haiku 5.5", true, Some(1000000)));
    }

    #[test]
    fn saca_solo_lo_que_molesta() {
        let mut s = Shape::first(Kind::OpenAi);
        assert!(s.relax("Unsupported value: 'reasoning_effort' does not support 'none'"));
        assert_eq!((s.effort, s.usage), (1, true));
        let mut s = Shape::first(Kind::Llama);
        assert!(s.relax("unknown field") && !s.extras && s.schema);
        assert!(s.relax("unknown field") && !s.schema && s.effort == 3 && !s.relax("unknown field"));
    }

    #[test]
    fn distingue_por_que_fallo() {
        assert_eq!(trouble(401, "{}"), Trouble::BadKey);
        assert_eq!(trouble(400, r#"[{"error":{"message":"API key not valid."}}]"#), Trouble::BadKey);
        assert_eq!(trouble(400, r#"{"error":{"message":"Your credit balance is too low"}}"#), Trouble::Limit);
        assert_eq!(trouble(500, r#"{"error":{"message":"boom"}}"#), Trouble::Other("500: boom".into()));
    }

    #[test]
    fn solo_lo_de_esta_mac_es_local() {
        assert!(Server::local().iter().all(Server::on_this_mac));
        assert!(!Server::cloud().iter().any(Server::on_this_mac));
        assert!(!Server { base: "http://127.0.0.1.malo.com".into(), ..Server::new(Kind::Custom) }.on_this_mac());
    }
}
