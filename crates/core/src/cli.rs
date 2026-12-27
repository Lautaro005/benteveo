//! Claude Code y Codex por su programa oficial, con la cuenta que ya está conectada.
//!
//! Van sin herramientas, sin servidores MCP y en una carpeta vacía: acá solo contestan qué paso
//! sigue. Si igual intentan usar una, se corta el pedido.

use crate::models::{Ask, Model, Server, Skills, Trouble, Usage, base64};
use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex,
    time::timeout,
};

struct Proc {
    _child: Child,
    to: ChildStdin,
    from: Lines<BufReader<ChildStdout>>,
}

impl Proc {
    async fn send(&mut self, v: &Value) -> Result<()> {
        self.to.write_all(format!("{v}\n").as_bytes()).await?;
        Ok(self.to.flush().await?)
    }
    /// La próxima línea que sea JSON.
    async fn next(&mut self) -> Result<Value> {
        loop {
            let l = self.from.next_line().await?.context("el programa se cerró")?;
            if let Ok(v) = serde_json::from_str(&l) {
                return Ok(v);
            }
        }
    }
    async fn reply(&mut self, id: u64) -> Result<Value> {
        loop {
            let v = self.next().await?;
            if v["id"] == id && v.get("method").is_none() {
                if let Some(e) = v.get("error") {
                    bail!(Trouble::Other(crate::text::clip(e["message"].as_str().unwrap_or("error"), 140)));
                }
                return Ok(v["result"].clone());
            }
        }
    }
}

/// Un proceso que ya arrancó y espera un pedido con estas instrucciones.
struct Ready {
    what: (String, String),
    p: Proc,
}

struct Codex {
    p: Proc,
    n: u64,
    /// Conversación vacía lista para usar.
    thread: Option<((String, String), String)>,
}

#[derive(Default)]
pub struct Programs {
    claude: Mutex<Option<Ready>>,
    codex: Mutex<Option<Codex>>,
}

/// Una app abierta desde el Dock no hereda el PATH de la terminal.
fn folders() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut v: Vec<PathBuf> = [".local/bin", ".claude/local", ".npm-global/bin", ".bun/bin", ".volta/bin", ".cargo/bin"].iter().map(|x| home.join(x)).collect();
    v.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    v
}

pub fn find(program: &str) -> Option<PathBuf> {
    folders().into_iter().map(|d| d.join(program)).find(|p| p.is_file())
}

fn command(program: &str) -> Result<Command> {
    let path = find(program).ok_or(Trouble::Missing)?;
    let work = std::env::temp_dir().join("benteveo-vacia");
    std::fs::create_dir_all(&work)?;
    let mut c = Command::new(path);
    c.current_dir(work)
        .env("PATH", std::env::join_paths(folders())?)
        // Con la cuenta del programa, no con una clave suelta del entorno.
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("CLAUDECODE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    Ok(c)
}

fn spawn(mut c: Command) -> Result<Proc> {
    let mut child = c.spawn()?;
    let (to, from) = (child.stdin.take().context("stdin")?, child.stdout.take().context("stdout")?);
    Ok(Proc { _child: child, to, from: BufReader::new(from).lines() })
}

async fn output(program: &str, args: &[&str]) -> Result<String> {
    let mut c = command(program)?;
    let o = timeout(Duration::from_secs(8), c.args(args).stdin(Stdio::null()).output()).await??;
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn claude(model: Option<&str>, system: &str) -> Result<Proc> {
    let mut c = command("claude")?;
    c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
        .args(["--tools", "", "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence", "--disable-slash-commands", "--effort", "low"])
        .args(["--system-prompt", system])
        .env("MAX_THINKING_TOKENS", "0");
    if let Some(m) = model {
        c.args(["--model", m]);
    }
    spawn(c)
}

fn ms(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1000.0
}

type Answer = (String, Usage, Option<u32>);

impl Programs {
    pub async fn rest(&self) {
        self.claude.lock().await.take();
        self.codex.lock().await.take();
    }

    pub async fn claude_models(&self, s: &Server) -> Result<Vec<Model>> {
        let who: Value = serde_json::from_str(&output("claude", &["auth", "status"]).await?).unwrap_or_default();
        if who["loggedIn"] != true {
            bail!(Trouble::NoLogin);
        }
        let mut p = claude(None, "-")?;
        p.send(&json!({"type":"control_request","request_id":"1","request":{"subtype":"initialize"}})).await?;
        let v = timeout(Duration::from_secs(12), async {
            loop {
                let v = p.next().await?;
                if v["type"] == "control_response" {
                    return anyhow::Ok(v);
                }
            }
        })
        .await??;
        let all = v["response"]["response"]["models"].as_array().cloned().unwrap_or_default();
        Ok(all
            .iter()
            // «default» repite a otro de la lista.
            .filter(|m| m["value"] != "default")
            .filter_map(|m| Some(Model { name: m["displayName"].as_str()?.into(), skills: Skills { sees: true, tools: true, ..Default::default() }, ..Model::new(s.clone(), m["value"].as_str()?) }))
            .collect())
    }

    /// Deja el programa abierto, sin mandarle nada.
    pub async fn claude_ready(&self, m: &Model, system: &str) -> Result<()> {
        let what = (m.id.clone(), system.to_string());
        let mut slot = self.claude.lock().await;
        if slot.as_ref().is_none_or(|r| r.what != what) {
            *slot = Some(Ready { p: claude(Some(&m.id), system)?, what });
        }
        Ok(())
    }

    pub async fn claude_ask(&self, m: &Model, a: &Ask, on: &mut (dyn FnMut(&str) + Send)) -> Result<Answer> {
        let start = Instant::now();
        let what = (m.id.clone(), a.system.clone());
        let ready = self.claude.lock().await.take().filter(|r| r.what == what);
        let mut p = match ready {
            Some(r) => r.p,
            None => claude(Some(&m.id), &a.system)?,
        };
        let mut parts = Vec::new();
        if let Some(j) = &a.image_jpeg {
            parts.push(json!({"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":base64(j)}}));
        }
        parts.push(json!({"type":"text","text":a.user}));
        p.send(&json!({"type":"user","message":{"role":"user","content":parts}})).await?;
        let (mut out, mut u) = (String::new(), Usage::default());
        let window = loop {
            let v = timeout(Duration::from_secs(60), p.next()).await.map_err(|_| Trouble::Offline)??;
            if v["type"] == "stream_event" {
                if v["event"]["content_block"]["type"] == "tool_use" {
                    bail!(Trouble::Refused);
                }
                if let Some(t) = v["event"]["delta"]["text"].as_str().filter(|t| !t.is_empty()) {
                    if out.is_empty() {
                        u.first_token_ms = ms(start);
                    }
                    out.push_str(t);
                    on(&out);
                }
            } else if v["type"] == "result" {
                if v["is_error"] == true {
                    let t = v["result"].as_str().unwrap_or("error");
                    let low = t.to_lowercase();
                    bail!(if low.contains("limit") {
                        Trouble::Limit
                    } else if low.contains("log in") || low.contains("login") {
                        Trouble::NoLogin
                    } else {
                        Trouble::Other(crate::text::clip(t, 140))
                    });
                }
                let g = |k: &str| v["usage"][k].as_u64().unwrap_or(0) as u32;
                u.cached = g("cache_read_input_tokens");
                u.prompt = g("input_tokens") + u.cached + g("cache_creation_input_tokens");
                u.output = g("output_tokens");
                break v["modelUsage"].as_object().and_then(|o| o.values().filter_map(|x| x["contextWindow"].as_u64()).max()).map(|n| n as u32);
            }
        };
        u.total_ms = ms(start);
        // El paso siguiente encuentra otro ya abierto.
        let _ = self.claude_ready(m, &a.system).await;
        Ok((out, u, window))
    }

    async fn codex_open(&self, slot: &mut Option<Codex>) -> Result<()> {
        if let Some(c) = slot
            && c.p._child.try_wait().is_ok_and(|x| x.is_none())
        {
            return Ok(());
        }
        // Se apaga lo que le daría herramientas. Un interruptor que esta versión no conoce la haría fallar.
        const OFF: &[&str] = &[
            "shell_tool",
            "unified_exec",
            "apps",
            "browser_use",
            "browser_use_external",
            "computer_use",
            "in_app_browser",
            "plugins",
            "remote_plugin",
            "image_generation",
            "goals",
            "multi_agent",
            "hooks",
            "view_image",
            "sleep_tool",
            "code_mode_host",
            "memories",
            "tool_suggest",
        ];
        let known = output("codex", &["features", "list"]).await?;
        let mut c = command("codex")?;
        c.args(["app-server", "-c", "mcp_servers={}"]);
        for f in OFF.iter().filter(|f| known.lines().any(|l| l.split_whitespace().next() == Some(f) && !l.contains("removed"))) {
            c.args(["-c", &format!("features.{f}=false")]);
        }
        let mut p = spawn(c)?;
        p.send(&json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"benteveo","title":"Benteveo","version":env!("CARGO_PKG_VERSION")}}})).await?;
        timeout(Duration::from_secs(12), p.reply(1)).await??;
        p.send(&json!({"method":"initialized"})).await?;
        *slot = Some(Codex { p, n: 1, thread: None });
        Ok(())
    }

    pub async fn codex_models(&self, s: &Server) -> Result<Vec<Model>> {
        let mut slot = self.codex.lock().await;
        self.codex_open(&mut slot).await?;
        let c = slot.as_mut().expect("abierto");
        let who = c.call("account/read", json!({})).await?;
        if who["account"].is_null() && who["requiresOpenaiAuth"] == true {
            bail!(Trouble::NoLogin);
        }
        let v = c.call("model/list", json!({})).await?;
        Ok(v["data"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|m| m["hidden"] != true)
            .filter_map(|m| {
                let sees = m["inputModalities"].as_array().is_some_and(|a| a.iter().any(|x| x == "image"));
                Some(Model { name: m["displayName"].as_str()?.replace('-', " "), skills: Skills { sees, tools: true, ..Default::default() }, ..Model::new(s.clone(), m["id"].as_str()?) })
            })
            .collect())
    }

    pub async fn codex_ready(&self, m: &Model, system: &str) -> Result<()> {
        let mut slot = self.codex.lock().await;
        self.codex_open(&mut slot).await?;
        slot.as_mut().expect("abierto").thread(m, system).await
    }

    pub async fn codex_ask(&self, m: &Model, a: &Ask, on: &mut (dyn FnMut(&str) + Send)) -> Result<Answer> {
        let start = Instant::now();
        let mut slot = self.codex.lock().await;
        self.codex_open(&mut slot).await?;
        // Si se descarta el pedido por la mitad, el proceso se cierra: no queda nada generando.
        let mut c = slot.take().expect("abierto");
        c.thread(m, &a.system).await?;
        let (_, thread) = c.thread.take().expect("conversación");
        let mut input = vec![json!({"type":"text","text":a.user})];
        if let Some(j) = &a.image_jpeg {
            input.push(json!({"type":"image","url":format!("data:image/jpeg;base64,{}", base64(j))}));
        }
        c.n += 1;
        let id = c.n;
        c.p.send(&json!({"id":id,"method":"turn/start","params":{"threadId":thread,"input":input,"effort":"low"}})).await?;
        let (mut out, mut u, mut window) = (String::new(), Usage::default(), None);
        loop {
            let v = timeout(Duration::from_secs(60), c.p.next()).await.map_err(|_| Trouble::Offline)??;
            let p = &v["params"];
            match v["method"].as_str().unwrap_or("") {
                "" if v["id"] == id && v.get("error").is_some() => bail!(Trouble::Other(crate::text::clip(v["error"]["message"].as_str().unwrap_or("error"), 140))),
                "item/started" if !["userMessage", "agentMessage", "reasoning"].contains(&p["item"]["type"].as_str().unwrap_or("")) => bail!(Trouble::Refused),
                // Antes de la respuesta final puede mandar un adelanto: vale el último mensaje.
                "item/started" if p["item"]["type"] == "agentMessage" => out.clear(),
                "item/agentMessage/delta" => {
                    if u.first_token_ms == 0.0 {
                        u.first_token_ms = ms(start);
                    }
                    out.push_str(p["delta"].as_str().unwrap_or(""));
                    on(&out);
                }
                "thread/tokenUsage/updated" => {
                    let (l, g) = (&p["tokenUsage"]["last"], |x: &Value| x.as_u64().unwrap_or(0) as u32);
                    (u.prompt, u.cached, u.output) = (g(&l["inputTokens"]), g(&l["cachedInputTokens"]), g(&l["outputTokens"]));
                    window = p["tokenUsage"]["modelContextWindow"].as_u64().map(|n| n as u32);
                }
                "error" if p["willRetry"] != true => {
                    let t = p["error"]["message"].as_str().unwrap_or("error");
                    bail!(if t.to_lowercase().contains("limit") { Trouble::Limit } else { Trouble::Other(crate::text::clip(t, 140)) });
                }
                "turn/completed" => break,
                _ => {}
            }
        }
        u.total_ms = ms(start);
        let _ = c.thread(m, &a.system).await;
        *slot = Some(c);
        Ok((out, u, window))
    }
}

impl Codex {
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.n += 1;
        self.p.send(&json!({"id":self.n,"method":method,"params":params})).await?;
        timeout(Duration::from_secs(12), self.p.reply(self.n)).await?
    }
    /// Una conversación nueva por pedido: cada uno lleva todo lo que hace falta.
    async fn thread(&mut self, m: &Model, system: &str) -> Result<()> {
        let what = (m.id.clone(), system.to_string());
        if self.thread.as_ref().is_some_and(|t| t.0 == what) {
            return Ok(());
        }
        let v = self.call("thread/start", json!({"model":m.id,"sandbox":"read-only","approvalPolicy":"never","ephemeral":true,"baseInstructions":system})).await?;
        self.thread = Some((what, v["thread"]["id"].as_str().context("sin conversación")?.into()));
        Ok(())
    }
}
