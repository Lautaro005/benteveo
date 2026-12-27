import { expect, test } from "@playwright/test";
import { defaults, LANGS, type Lang, LOOKS, NEMO, open, sound } from "./fake";

const SECTIONS = ["general", "models", "voice", "behavior", "memory", "permissions", "privacy", "about"];

for (const [lang, dark] of LOOKS)
    test(`todas las secciones (${lang}, ${dark ? "oscuro" : "claro"})`, async ({ page }, info) => {
      test.setTimeout(40_000);
      const b = await open(page, "settings", { lang, dark });
      for (const s of SECTIONS) {
        await page.getByRole("button", { name: b.t(`sec_${s}`), exact: true }).click();
        await expect(page.getByRole("heading", { level: 1 })).toHaveText(b.t(`sec_${s}`));
        await sound(page, b.errors);
        await page.screenshot({ path: info.outputPath(`${s}.png`) });
      }
    });

for (const lang of LANGS)
test(`con la ventana al mínimo nada se corta (${lang})`, async ({ page }) => {
  test.setTimeout(40_000);
  const b = await open(page, "settings", { lang, size: [640, 440] });
  for (const s of SECTIONS) {
    await page.getByRole("button", { name: b.t(`sec_${s}`), exact: true }).click();
    await sound(page, b.errors);
  }
});

test("se recorre con el teclado", async ({ page }) => {
  const b = await open(page, "settings");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: b.t("sec_models") })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(b.t("sec_models"));
  const sw = page.getByRole("switch").first();
  await sw.focus();
  await page.keyboard.press("Space");
  await expect(sw).toHaveAttribute("aria-checked", "false");
  expect(await b.calls("model_toggle")).toEqual([{ slot: NEMO, on: false }]);
});

test("cambia el idioma y el tema, y si no se pudo guardar vuelve atrás", async ({ page }) => {
  const b = await open(page, "settings");
  await page.getByRole("radio", { name: b.t("theme_dark") }).check();
  expect(await b.calls("set")).toEqual([{ change: { theme: "dark" } }]);
  await page.getByRole("combobox", { name: b.t("lang") }).selectOption("en");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("General");
  await expect(page.getByText("Open at login")).toBeVisible();
  await b.change("w.fail.set = 'login_failed'");
  await page.getByRole("switch", { name: "Open at login" }).click();
  await expect(page.getByRole("alert")).toContainText("Login Items");
  await expect(page.getByRole("switch", { name: "Open at login" })).toHaveAttribute("aria-checked", "false");
});

test("elige un atajo apretándolo", async ({ page }) => {
  const b = await open(page, "settings");
  const change = page.getByRole("button", { name: b.t("change"), exact: true });
  await change.click();
  await expect(page.getByText(b.t("shortcut_press"))).toBeVisible();
  await b.change("w.fail.set = 'shortcut_bad'");
  await page.keyboard.press("a");
  await expect(page.getByRole("alert")).toHaveText(b.t("shortcut_bad"));
  await b.change("delete w.fail.set");
  await page.keyboard.press("Alt+KeyB");
  await expect(page.locator("kbd")).toHaveText(["⌥", "B"]);
  expect((await b.calls("shortcut_pause")).map((x: { on: boolean }) => x.on)).toEqual([true, false]);
  await change.click();
  await page.keyboard.press("Escape");
  await expect(page.locator("kbd")).toHaveCount(2);
});

test("un modelo de afuera se usa recién después de leer qué recibe", async ({ page }) => {
  const b = await open(page, "settings", { hash: "models" });
  const pick = page.getByRole("combobox", { name: b.t("who_decides") });
  await expect(pick.locator("option", { hasText: "Haiku 5.5" })).toHaveCount(1);
  await pick.selectOption({ label: "Haiku 5.5" });
  const box = page.getByRole("alertdialog");
  await expect(box.locator("strong")).toHaveText(b.t("agree_title", { m: "Haiku 5.5", x: "Anthropic" }));
  await expect(box.getByRole("listitem")).toHaveText(["gets_ask", "gets_screen", "gets_picture", "gets_memory"].map((k) => b.t(k)));
  await expect(box).toContainText(b.t("gets_never", { x: "Anthropic" }));
  await expect(box.getByRole("button", { name: b.t("cancel") })).toBeFocused();
  expect(await b.calls("model_choose")).toEqual([]);
  await sound(page, b.errors);
  await box.getByRole("button", { name: b.t("cancel") }).click();
  await expect(pick).toHaveValue("");
  await pick.selectOption({ label: "Haiku 5.5" });
  await box.getByRole("button", { name: b.t("agree_yes", { m: "Haiku 5.5" }) }).click();
  await expect(pick).toHaveValue("app:claude-code|Haiku 5.5");
  expect(await b.calls("model_choose")).toEqual([{ slot: "app:claude-code|Haiku 5.5", eyes: false, agree: true }]);
  // Aceptarlo una vez no lo esconde: mientras esté elegido, la lista sigue a la vista.
  await expect(box).toHaveCount(0);
  await expect(page.locator(".leaves strong")).toHaveText(b.t("agree_title", { m: "Haiku 5.5", x: "Anthropic" }));
  await expect(page.locator(".leaves").getByRole("listitem")).toHaveCount(4);
  await sound(page, b.errors);
});

test("antes de elegir ya dice que uno de la nube recibe datos", async ({ page }) => {
  const b = await open(page, "settings", { hash: "models" });
  await expect(page.getByText(b.t("cloud_hint"))).toBeVisible();
  await expect(page.getByText(b.t("w4_out_text"))).toBeVisible();
  await expect(page.getByText(b.t("server_hint"))).toBeVisible();
});

test("el que ubica en la imagen se acepta aparte, porque recibe otra cosa", async ({ page }) => {
  const b = await open(page, "settings", { hash: "models" });
  const box = page.getByRole("alertdialog");
  await page.getByRole("combobox", { name: b.t("who_looks") }).selectOption({ label: "Haiku 5.5" });
  await expect(box).toContainText(b.t("gets_eyes", { x: "Anthropic" }));
  await expect(box.getByRole("listitem")).toHaveCount(0);
  await box.getByRole("button", { name: b.t("agree_yes", { m: "Haiku 5.5" }) }).click();
  await expect(page.locator(".leaves")).toHaveText(b.t("gets_eyes", { x: "Anthropic" }) + b.t("gets_never", { x: "Anthropic" }));
  await sound(page, b.errors);
  await page.getByRole("combobox", { name: b.t("who_decides") }).selectOption({ label: "Haiku 5.5" });
  await expect(box.getByRole("listitem")).toHaveCount(4);
});

test("un modelo de la nube de Ollama no pasa por uno de esta compu", async ({ page }) => {
  const m = (id: string, away: boolean) => ({ slot: `http://127.0.0.1:11434|${id}`, id, name: id, skills: { sees: false, points: false, hears: false, speaks: false, tools: true }, trial: null, context: 131072, loaded: false, on: true, away });
  const providers = defaults.providers.map((p) => (p.kind === "ollama" ? { ...p, state: "ready", models: [m("grande:120b-cloud", true), m("chico:4b", false)] } : p));
  const b = await open(page, "settings", { hash: "models", world: { providers } });
  await expect(page.getByText(b.t("m_away", { x: "Ollama" }))).toHaveCount(1);
  const pick = page.getByRole("combobox", { name: b.t("who_decides") });
  await pick.selectOption({ label: "grande:120b-cloud" });
  await expect(page.getByRole("alertdialog").locator("strong")).toHaveText(b.t("agree_title", { m: "grande:120b-cloud", x: "Ollama" }));
  await pick.selectOption({ label: "chico:4b" });
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  expect(await b.calls("model_choose")).toEqual([{ slot: "http://127.0.0.1:11434|chico:4b", eyes: false, agree: false }]);
});

test("en Privacidad dice qué sale y si la memoria va", async ({ page }) => {
  const settings = { ...defaults.settings, memory: { learn: true, outside: false } };
  const b = await open(page, "settings", { hash: "privacy", world: { settings, status: { ...defaults.status, model: "Haiku 5.5", outside: "Anthropic" } } });
  await expect(page.locator(".leaves").getByRole("listitem")).toHaveText(["gets_ask", "gets_screen", "gets_picture", "gets_no_memory"].map((k) => b.t(k)));
  await sound(page, b.errors);
});

test("un modelo apagado deja de aparecer para elegir", async ({ page }) => {
  const b = await open(page, "settings", { hash: "models" });
  const pick = page.getByRole("combobox", { name: b.t("who_decides") });
  await expect(pick.locator("option", { hasText: "Qwen3.5 4B" })).toHaveCount(1);
  const sw = page.getByRole("switch", { name: b.t("toggle_model", { x: "Qwen3.5 4B" }) });
  await sw.click();
  await expect(pick.locator("option", { hasText: "Qwen3.5 4B" })).toHaveCount(0);
  await expect(page.getByText(b.t("m_off"))).toBeVisible();
  await sw.click();
  await expect(pick.locator("option", { hasText: "Qwen3.5 4B" })).toHaveCount(1);
});

test("prueba un modelo y dice lo que mostró", async ({ page }) => {
  const b = await open(page, "settings", { hash: "models" });
  await page.getByRole("button", { name: `${b.t("try")} LFM3 Omni 2B` }).click();
  await expect(page.getByText("Decide un paso en 0,7 s, acertó 3 de 3").first()).toBeVisible();
  await b.change("w.fail.model_try = 'El modelo no contesta. ¿Está prendido?'");
  await page.getByRole("button", { name: `${b.t("try")} Qwen3.5 4B` }).click();
  await expect(page.getByRole("alert")).toHaveText("El modelo no contesta. ¿Está prendido?");
});

test("la clave se guarda y no se vuelve a mostrar", async ({ page }) => {
  const b = await open(page, "settings", { hash: "models" });
  await page.getByRole("button", { name: b.t("key_add") }).click();
  const field = page.getByLabel(b.t("key_of", { x: "Anthropic" }));
  await expect(field).toBeFocused();
  await expect(field).toHaveAttribute("type", "password");
  await field.fill("clave-de-prueba");
  await sound(page, b.errors);
  await field.press("Enter");
  await expect(field).toHaveCount(0);
  expect(await b.calls("key")).toEqual([{ base: "https://api.anthropic.com", key: "clave-de-prueba" }]);
  expect(await page.content()).not.toContain("clave-de-prueba");
  await page.getByRole("button", { name: b.t("key_change") }).first().click();
  await expect(page.locator("input[type=password]")).toHaveValue("");
});

test("agrega y quita un servidor propio, y explica una dirección mala", async ({ page }) => {
  const b = await open(page, "settings", { hash: "models" });
  await page.getByRole("button", { name: b.t("server_add") }).click();
  const field = page.getByLabel(b.t("server_address"));
  await b.change("w.fail.server_add = 'server_http'");
  await field.fill("http://ia.ejemplo.com");
  await field.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(b.t("server_http"));
  await sound(page, b.errors);
  await b.change("delete w.fail.server_add");
  await field.fill("localhost:8080");
  await field.press("Enter");
  await expect(page.getByRole("heading", { name: "localhost:8080" })).toBeVisible();
  await page.getByRole("button", { name: `${b.t("server_remove")}: localhost:8080` }).click();
  await expect(page.getByRole("heading", { name: "localhost:8080" })).toHaveCount(0);
});

test("bloquea y desbloquea", async ({ page }) => {
  const b = await open(page, "settings", { hash: "privacy" });
  await page.getByRole("combobox", { name: b.t("block_app_add") }).selectOption({ label: "Notas" });
  await expect(page.getByRole("button", { name: b.t("unblock", { x: "Notas" }) })).toBeVisible();
  await page.getByRole("button", { name: b.t("unblock", { x: "Contraseñas" }) }).click();
  await expect(page.getByRole("button", { name: b.t("unblock", { x: "Contraseñas" }) })).toHaveCount(0);
  const field = page.getByLabel(b.t("block_site_add"));
  await field.fill("diario.example");
  await field.press("Enter");
  await expect(page.getByRole("button", { name: b.t("unblock", { x: "diario.example" }) })).toBeVisible();
  await expect(field).toHaveValue("");
  await b.change("w.fail.block = 'site_bad'");
  await field.fill("diario");
  await field.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(b.t("site_bad"));
});

test("borrar todo pide una confirmación", async ({ page }) => {
  const b = await open(page, "settings", { hash: "privacy" });
  await page.getByRole("button", { name: b.t("wipe_go") }).click();
  const box = page.getByRole("alertdialog");
  await expect(box.getByRole("button", { name: b.t("cancel") })).toBeFocused();
  expect(await b.calls("wipe")).toEqual([]);
  await sound(page, b.errors);
  await box.getByRole("button", { name: b.t("wipe_go") }).click();
  expect(await b.calls("wipe")).toHaveLength(1);
});

test("la memoria se ve, se edita, se confirma y se borra", async ({ page }) => {
  const b = await open(page, "settings", { hash: "memory" });
  const row = (x: string) => page.getByRole("listitem").filter({ hasText: x });
  await expect(row("guiones")).toContainText(`${b.t("mem_way")}. ${b.t("mem_fixed")}`);
  await expect(row("guiones")).toContainText(b.t("mem_before", { x: "las listas con números" }));
  await expect(row("Español").getByRole("button")).toHaveCount(1);
  // Editar, con error y cancelando con Escape.
  await page.getByRole("button", { name: b.t("mem_edit_x", { x: "usa Spotify para música" }) }).click();
  const field = page.getByRole("textbox", { name: b.t("mem_edit_x", { x: "usa Spotify para música" }) });
  await expect(field).toBeFocused();
  await b.change("w.fail.memory_write = 'mem_secret'");
  await field.fill("mi clave es 1234");
  await field.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(b.t("mem_secret"));
  await sound(page, b.errors);
  await b.change("delete w.fail.memory_write");
  await field.press("Escape");
  await expect(row("Spotify")).toBeVisible();
  await page.getByRole("button", { name: b.t("mem_edit_x", { x: "usa Spotify para música" }) }).click();
  await field.fill("usa Tidal para música");
  await field.press("Enter");
  await expect(row("Tidal")).toContainText(b.t("mem_typed"));
  // Lo que no es seguro se puede confirmar.
  await page.getByRole("button", { name: b.t("mem_yes_x", { x: "los mails sin saludo" }) }).click();
  await expect(page.getByRole("heading", { name: b.t("mem_guess") })).toHaveCount(0);
  await page.getByRole("button", { name: b.t("mem_delete_x", { x: "los mails sin saludo" }) }).click();
  await expect(row("saludo")).toHaveCount(0);
  await page.getByLabel(b.t("mem_add"), { exact: true }).fill("vive en Rosario");
  await page.keyboard.press("Enter");
  await expect(row("Rosario")).toBeVisible();
  expect(await b.calls("memory_write")).toHaveLength(3);
  expect(await b.calls("memory_remove")).toEqual([{ id: 3 }]);
});

test("la memoria se pausa, se exporta y se empieza de cero", async ({ page }, info) => {
  const b = await open(page, "settings", { hash: "memory" });
  await page.getByRole("switch", { name: b.t("mem_learn") }).click();
  await page.getByRole("switch", { name: b.t("mem_outside") }).click();
  expect((await b.calls("set")).at(-1)).toEqual({ change: { memory: { learn: false, outside: false } } });
  await page.getByRole("button", { name: b.t("mem_export"), exact: true }).click();
  await expect(page.getByRole("status")).toHaveText(b.t("mem_export_done"));
  await page.getByRole("button", { name: b.t("mem_clear_go") }).click();
  const box = page.getByRole("alertdialog");
  await expect(box.getByRole("button", { name: b.t("cancel") })).toBeFocused();
  expect(await b.calls("memory_clear")).toEqual([]);
  await sound(page, b.errors);
  await page.screenshot({ path: info.outputPath("empezar.png") });
  await box.getByRole("button", { name: b.t("mem_clear_go") }).click();
  await expect(page.getByRole("heading", { name: b.t("mem_none") })).toBeVisible();
  await expect(page.getByRole("button", { name: b.t("mem_export"), exact: true })).toBeDisabled();
  await sound(page, b.errors);
  await page.screenshot({ path: info.outputPath("vacia.png") });
  // Lo aprendido en segundo plano aparece solo.
  await b.change("w.memory.push({ id: 7, kind: 'name', text: 'se llama Ana', source: 'said', fix: false, last: 1798000000000, times: 1, sure: true })");
  await b.emit("memory");
  await expect(page.getByText("se llama Ana")).toBeVisible();
});

test("aguanta nombres larguísimos", async ({ page }) => {
  const providers = structuredClone(defaults.providers);
  const name = "un-modelo-con-un-nombre-interminable-que-alguien-puso-sin-pensar-GGUF-Q4_K_M-instruct-edicion-especial";
  Object.assign((providers[0]!.models as Record<string, unknown>[])[0]!, { name });
  providers[0]!.name = "Un servidor con un nombre bastante más largo de lo normal, de esos que no entran";
  const b = await open(page, "settings", { hash: "models", size: [640, 480], world: { providers, advice: { ...defaults.advice, name } } });
  await expect(page.locator(".model").first()).toBeVisible();
  expect(await page.evaluate(() => document.querySelector("main")!.scrollWidth - document.querySelector("main")!.clientWidth)).toBeLessThanOrEqual(1);
  expect(b.errors).toEqual([]);
});

test("la voz se elige, se prueba y dice si falló", async ({ page }) => {
  const b = await open(page, "settings", { hash: "voice" });
  await page.getByRole("combobox", { name: b.t("voice_ear") }).selectOption({ label: "LFM3 Omni 2B" });
  await page.getByRole("combobox", { name: b.t("voice_lang") }).selectOption("es");
  await page.getByRole("switch", { name: b.t("voice_open") }).click();
  await page.getByRole("radio", { name: b.t("voice_read_reply") }).check();
  await page.getByRole("combobox", { name: b.t("voice_voice") }).selectOption("mac:paulina");
  await page.getByRole("radio", { name: b.t("voice_fast") }).check();
  expect((await b.calls("set")).at(-1)).toEqual({ change: { voice: { ear: "http://127.0.0.1:9931|lfm", lang: "es", open: true, read: "reply", voice: "mac:paulina", speed: "fast" } } });
  const play = page.getByRole("button", { name: b.t("voice_sample") });
  await play.click();
  await page.getByRole("button", { name: b.t("hush") }).click();
  await expect(play).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
  await play.click();
  await page.evaluate(() => (globalThis as any).__sample(false));
  await expect(page.getByRole("alert")).toHaveText(b.t("voice_failed"));
});

for (const lang of ["es", "en"] as Lang[])
  test(`sin permiso ni modelo que escuche, dice cómo seguir (${lang})`, async ({ page }, info) => {
    const b = await open(page, "settings", { lang, hash: "voice", world: { status: { ...defaults.status, mic: "new" }, voice: { ...defaults.voice, access: "new", ears: [], ear: null, voices: [] } } });
    await sound(page, b.errors);
    await page.screenshot({ path: info.outputPath("sin-oido.png"), fullPage: true });
    await page.getByRole("button", { name: b.t("voice_get_go") }).click();
    expect(await b.calls("open_site")).toEqual([{ which: "omni" }]);
    await page.getByRole("button", { name: b.t("p_allow") }).click();
    expect(await b.calls("permission")).toEqual([{ which: "mic" }]);
    await b.emit("status", { ...defaults.status, mic: "no" });
    await expect(page.getByRole("button", { name: b.t("open_settings") })).toBeVisible();
    await b.emit("status", defaults.status);
    await expect(page.getByText(b.t("p_on"))).toBeVisible();
  });
