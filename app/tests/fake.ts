import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

/** La app de mentira: contesta lo mismo que la de verdad, sin tocar la compu. */
export type Lang = "es" | "en" | "pt" | "fr" | "it" | "de";
export const LANGS: Lang[] = ["es", "en", "pt", "fr", "it", "de"];
/** Los dos idiomas de siempre en claro y en oscuro; los otros, una vez cada uno. */
export const LOOKS: [Lang, boolean][] = [["es", false], ["es", true], ["en", false], ["en", true], ["pt", false], ["fr", true], ["it", false], ["de", true]];
export const texts = (l: Lang): Record<string, string> => JSON.parse(readFileSync(new URL(`../../locales/${l}.json`, import.meta.url), "utf8")).ui;

const skills = (s: string) => ({ sees: s.includes("s"), points: s.includes("p"), hears: s.includes("h"), speaks: s.includes("v"), tools: s.includes("t") });
const model = (base: string, id: string, name: string, s: string, trial?: [number, number], context: number | null = 65536) => ({
  slot: `${base}|${id}`, id, name, skills: skills(s), trial: trial ? { skills: skills(s), right: trial[0], first_ms: trial[1], total_ms: trial[1] * 1.2 } : null, context, loaded: false, on: true, away: false,
});
const provider = (base: string, kind: string, name: string, to: string, state: string, models: unknown[] = [], more = {}) => ({
  base, kind, name, to, local: base.includes("127.0.0.1"), needs_key: ["anthropic", "openai", "gemini", "cheaperinference"].includes(kind), has_key: false, own: kind === "custom", agreed: false, agreed_eyes: false, state, detail: "", models, ...more,
});
const LLAMA = "http://127.0.0.1:9931";
export const NEMO = `${LLAMA}|nemotron`;
const CLAUDE = ["Haiku 5.5", "Sonnet 5.6", "Opus 5.6", "Haiku 4.5", "Fable 5.2"].map((n) => model("app:claude-code", n, n, "s", undefined, 1000000));

export const defaults = {
  status: { ax: true, screen: true, mic: "yes" as "new" | "no" | "yes", model: "Nemotron 3.5 Bolt E4B", slot: NEMO, outside: null as string | null, looks: null as string | null, shares: false, searched: true, busy: false, news: null as string | null },
  settings: {
    lang: null, theme: "system", shortcut: "Cmd+Shift+Space", login: false, pace: "normal", confirm: { edit: true, link: true }, cursor: { big: false, label: true }, memory: { learn: true, outside: true }, voice: { ear: null, lang: null, open: false, read: null, voice: null, speed: "normal" }, welcome: { step: 0, done: false }, updates: true, model: null, eyes: null,
  } as Record<string, unknown>,
  providers: [
    provider(LLAMA, "Llama", "Llama", "Llama", "ready", [model(LLAMA, "nemotron", "Nemotron 3.5 Bolt E4B", "t", [3, 963]), model(LLAMA, "qwen", "Qwen3.5 4B", "spt", [3, 584]), model(LLAMA, "lfm", "LFM3 Omni 2B", "shv")]),
    provider("http://127.0.0.1:1234", "lmstudio", "LM Studio", "LM Studio", "off"),
    provider("http://127.0.0.1:11434", "ollama", "Ollama", "Ollama", "empty"),
    provider("app:claude-code", "claudecode", "Claude Code", "Anthropic", "ready", CLAUDE),
    provider("app:codex", "codex", "Codex", "OpenAI", "login"),
    provider("https://api.anthropic.com", "anthropic", "Anthropic", "Anthropic", "nokey"),
    provider("https://generativelanguage.googleapis.com", "gemini", "Gemini", "Google", "badkey", [], { has_key: true }),
  ] as Record<string, unknown>[],
  advice: { gigas: 16, slot: NEMO, name: "Nemotron 3.5 Bolt E4B", measured: true, download: null } as Record<string, unknown>,
  blocked: {
    apps: [{ id: "com.apple.passwords", name: "Contraseñas", own: false }],
    sites: ["galicia.ar", "santander.com.ar", "bbva.com.ar", "mercadopago.com.ar", "paypal.com", "wise.com", "brubank.com", "uala.com.ar"].map((h) => ({ id: h, name: h, own: false })),
    others: [{ id: "com.apple.Notes", name: "Notas" }, { id: "com.apple.mail", name: "Mail" }],
  },
  log: [
    { at: 1_798_000_000_000, model: "Nemotron 3.5 Bolt E4B", ok: true, stopped: false, did: ["Abriendo Finder", "Tocando Nueva carpeta", "Escribiendo"], seconds: 6.4 },
    { at: 1_797_990_000_000, model: null, ok: false, stopped: true, did: [], seconds: 1.1 },
  ],
  memory: [
    { id: 5, kind: "way", text: "las listas siempre con guiones", source: "said", fix: true, last: 1_798_000_000_000, times: 2, before: "las listas con números", sure: true },
    { id: 4, kind: "app", text: "usa Spotify para música", source: "guess", fix: false, last: 1_797_990_000_000, times: 5, sure: true },
    { id: 2, kind: "nickname", text: "la facu es la carpeta Derecho 2026", source: "typed", fix: false, last: 1_797_900_000_000, times: 1, sure: true },
    { id: 1, kind: "language", text: "idioma habitual: Español", source: "guess", fix: false, last: 1_797_800_000_000, times: 9, sure: true },
    { id: 3, kind: "way", text: "los mails sin saludo", source: "guess", fix: true, last: 1_797_700_000_000, times: 1, sure: false },
  ] as Record<string, unknown>[],
  voice: {
    access: "yes", ears: [[`${LLAMA}|lfm`, "LFM3 Omni 2B"]], ear: "LFM3 Omni 2B", reads: "never", own: false, langs: [["en", "English"], ["es", "Español"]],
    voices: [
      { id: `${LLAMA}|lfm#female`, name: "female", model: "LFM3 Omni 2B", lang: null },
      { id: `${LLAMA}|lfm#male`, name: "male", model: "LFM3 Omni 2B", lang: null },
      { id: "mac:paulina", name: "Paulina", model: null, lang: "es-MX" },
      { id: "mac:monica", name: "Mónica", model: null, lang: "es-ES" },
    ],
  } as Record<string, unknown>,
  update: { stage: "idle", version: "", notes: "", done: 0, error: null, gigas: null, updated: false } as Record<string, unknown>,
  /** Órdenes que tienen que fallar, con su clave de error. */
  fail: {} as Record<string, string>,
};
export type World = typeof defaults;

export async function open(page: Page, window: "index" | "settings" | "welcome", o: { lang?: Lang; dark?: boolean; hash?: string; world?: Partial<World>; size?: [number, number] } = {}) {
  const lang = o.lang ?? "es";
  const errors: string[] = [];
  page.on("console", (m) => ["error", "warning"].includes(m.type()) && errors.push(m.text()));
  page.on("pageerror", (e) => errors.push(e.message));
  const [w, h] = o.size ?? { index: [600, 61], settings: [800, 600], welcome: [720, 600] }[window];
  await page.setViewportSize({ width: w!, height: h! });
  await page.emulateMedia({ colorScheme: o.dark ? "dark" : "light" });
  // La ventana de la barra cambia de tamaño como lo hace la app.
  await page.exposeFunction("__size", (above: number, below: number) => page.setViewportSize({ width: w!, height: Math.round(above + below) }));
  await page.addInitScript(
    ({ world, ui, lang }) => {
      const g = globalThis as never as Record<string, any>;
      const wait = new Map<number, (x: unknown) => void>();
      const on: { event: string; id: number }[] = [];
      let n = 1;
      const calls: [string, any][] = [];
      const emit = (event: string, payload?: unknown) => on.filter((l) => l.event === event).forEach((l) => wait.get(l.id)?.({ event, id: l.id, payload }));
      const find = (base: string) => world.providers.find((p) => p.base === base);
      const row = (slot: string) => (find(slot.split("|")[0]!)!.models as any[]).find((m) => m.slot === slot);
      const answer: Record<string, (a: any) => unknown> = {
        boot: () => ({ ui: ui[(world.settings.lang as Lang) || lang], lang: world.settings.lang || lang, langs: [["en", "English"], ["es", "Español"], ["pt", "Português"], ["fr", "Français"], ["it", "Italiano"], ["de", "Deutsch"]], status: world.status, settings: world.settings, version: "0.1.0" }),
        status: () => world.status,
        size: (a) => void g.__size(a.above, a.below),
        set: ({ change }) => {
          Object.assign(world.settings, change);
          setTimeout(() => emit("settings"));
          return { ...world.settings };
        },
        provider_list: () => world.providers,
        provider: ({ base }) => find(base),
        provider_fix: ({ base }) => find(base),
        key: ({ base, key }) => Object.assign(find(base)!, { has_key: !!key, state: key ? "ready" : "nokey" }),
        server_add: ({ address }) => {
          const base = `http://${address}`;
          world.providers.push({ ...find("http://127.0.0.1:1234")!, base, kind: "custom", name: address, own: true, local: true });
          return find(base);
        },
        server_remove: ({ base }) => void world.providers.splice(world.providers.findIndex((p) => p.base === base), 1),
        model_try: ({ slot }) => Object.assign(row(slot), { trial: { skills: row(slot).skills, right: 3, first_ms: 742, total_ms: 900 } }),
        model_toggle: ({ slot, on }) => (Object.assign(row(slot), { on }), { ...world.settings }),
        model_choose: ({ slot, eyes, agree }) => {
          const p = slot && find(slot.split("|")[0]);
          const out = p && (!p.local || row(slot).away);
          if (out && !p.agreed && !(eyes && p.agreed_eyes)) {
            if (!agree) throw "must_agree";
            p[eyes ? "agreed_eyes" : "agreed"] = true;
          }
          // La app contesta qué sale ahora de la compu.
          world.status[eyes ? "looks" : "outside"] = out ? p.to : null;
          if (!eyes && slot) Object.assign(world.status, { slot, model: row(slot).name });
          setTimeout(() => emit("status", { ...world.status }));
          world.settings[eyes ? "eyes" : "model"] = slot;
          return { ...world.settings };
        },
        advice: () => world.advice,
        blocked: () => world.blocked,
        block: ({ id, name, site, on }) => {
          const l = site ? world.blocked.sites : world.blocked.apps;
          if (on) l.unshift({ id, name, own: true });
          else l.splice(l.findIndex((x) => x.id === id), 1);
          return structuredClone(world.blocked);
        },
        log_read: () => world.log,
        memory_list: () => world.memory,
        memory_write: ({ id, text }) => {
          const f = world.memory.find((x) => x.id === id);
          if (f) Object.assign(f, { text, source: "typed", before: undefined });
          else world.memory.unshift({ id: 90 + world.memory.length, kind: "way", text, source: "typed", fix: false, last: 1_798_100_000_000, times: 1, sure: true });
          return world.memory;
        },
        memory_confirm: ({ id }) => (Object.assign(world.memory.find((x) => x.id === id)!, { source: "typed", sure: true }), world.memory),
        memory_remove: ({ id }) => (world.memory.splice(world.memory.findIndex((x) => x.id === id), 1), world.memory),
        memory_clear: () => (world.memory.splice(0), world.memory),
        memory_export: () => true,
        voice_info: () => world.voice,
        voice_sample: () => new Promise((r) => (g.__sample = r)),
        voice_hush: () => g.__sample?.(false),
        update_state: () => world.update,
        update_seen: () => {
          world.status.news = null;
          emit("status", world.status);
        },
        update_copy: () => true,
        demo: async ({ stops }) => {
          for (let i = 0; i < stops.length; i++) {
            await new Promise((r) => setTimeout(r, 30));
            emit("demo", i);
          }
        },
      };
      g.__calls = calls;
      g.__emit = emit;
      g.__world = world;
      g.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_: string, id: number) => void on.splice(on.findIndex((l) => l.id === id), 1) };
      g.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "x" }, currentWebview: { label: "x", windowLabel: "x" } },
        transformCallback: (f: (x: unknown) => void) => (wait.set(n, f), n++),
        unregisterCallback: (id: number) => void wait.delete(id),
        invoke: async (cmd: string, a: any = {}) => {
          if (cmd === "plugin:event|listen") return on.push({ event: a.event, id: a.handler }), a.handler;
          if (cmd === "plugin:event|unlisten") return;
          calls.push([cmd, structuredClone(a)]);
          if (world.fail[cmd]) throw world.fail[cmd];
          return structuredClone(await answer[cmd]?.(a)) ?? null;
        },
      };
    },
    { world: structuredClone({ ...defaults, ...o.world }), ui: Object.fromEntries(LANGS.map((l) => [l, texts(l)])) as Record<Lang, Record<string, string>>, lang },
  );
  await page.goto(`/${window}.html${o.hash ? `#${o.hash}` : ""}`);
  await page.locator("#root > *").first().waitFor();
  await page.evaluate(() => document.fonts.ready);
  return {
    t: (k: string, v: Record<string, string | number> = {}) => {
      const x = texts(lang)[k];
      if (x === undefined) throw new Error(`falta ${k}`);
      return x.replace(/\{(\w+)\}/g, (_, y: string) => String(v[y]));
    },
    emit: (event: string, payload?: unknown) => page.evaluate(([e, p]) => (globalThis as any).__emit(e, p), [event, payload] as const),
    calls: (cmd: string) => page.evaluate((c) => (globalThis as any).__calls.filter((x: any) => x[0] === c).map((x: any) => x[1]), cmd),
    change: (f: string) => page.evaluate((x) => new Function("w", x)((globalThis as any).__world), f),
    errors,
  };
}

/** Lo que tiene que cumplir cualquier pantalla en cualquier estado. */
export async function sound(page: Page, errors: string[]) {
  await page.waitForTimeout(320); // que terminen las transiciones: a medio camino el contraste es otro
  const r = await new AxeBuilder({ page }).analyze();
  expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ") + " " + (n.any[0]?.message ?? "")).join(" | ")}`)).toEqual([]);
  const text = await page.locator("body").innerText();
  expect(text, "hay claves sin traducir").not.toMatch(/\b[a-z0-9]+_[a-z0-9_]+\b/);
  expect(text).not.toMatch(/\{\w+\}|\u2014|undefined|NaN/);
  expect(await page.evaluate(() => [...document.querySelectorAll("main, .top, .do, nav, body")].filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.className || e.tagName)), "algo se sale a lo ancho").toEqual([]);
  const out = await page.evaluate(() => [...document.querySelectorAll("button, h1, h2, h3, p, small, strong, label, select, kbd")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && !e.closest(".sr") && (r.right > innerWidth + 1 || r.left < -1); }).map((e) => e.textContent));
  expect(out, "algo queda afuera de la ventana").toEqual([]);
  expect(errors).toEqual([]);
}
