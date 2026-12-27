import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { defaults, open, texts, type Lang } from "./fake";

// Las imágenes del sitio salen de la interfaz de verdad: `sh scripts/shots.sh`. En las pruebas de siempre no corren.
const out = process.env.SHOTS;
test.skip(!out, "solo con SHOTS=carpeta");
const at = (d: number) => Date.UTC(2026, 11, 27 - d, 15);
const fact = (id: number, kind: string, text: string, source: string, days: number, more = {}) => ({ id, kind, text, source, fix: false, last: at(days), times: 1, sure: true, ...more });
const facts: Record<string, Record<string, unknown>[]> = {
  en: [
    fact(1, "way", "lists always with dashes", "said", 0, { fix: true, times: 2, before: "lists with numbers" }),
    fact(2, "nickname", "the club folder is Book club 2026", "typed", 1),
    fact(3, "app", "uses Spotify for music", "guess", 2, { times: 5 }),
    fact(4, "way", "emails without a greeting", "guess", 3, { fix: true, sure: false }),
  ],
  es: [
    fact(1, "way", "las listas siempre con guiones", "said", 0, { fix: true, times: 2, before: "las listas con números" }),
    fact(2, "nickname", "la carpeta del club es Club de lectura 2026", "typed", 1),
    fact(3, "app", "usa Spotify para música", "guess", 2, { times: 5 }),
    fact(4, "way", "los mails sin saludo", "guess", 3, { fix: true, sure: false }),
  ],
};
const world = (l: string) => ({
  providers: structuredClone(defaults.providers).map((p) => (p.name === "Gemini" ? { ...p, has_key: false, state: "nokey" } : p)),
  memory: facts[l]!,
  blocked: { ...defaults.blocked, apps: [{ id: "com.apple.passwords", name: l === "en" ? "Passwords" : "Contraseñas", own: false }], sites: ["paypal.com", "chase.com", "santander.com", "wise.com", "itau.com.br", "bbva.com", "mercadopago.com", "revolut.com"].map((h) => ({ id: h, name: h, own: false })) },
});

for (const l of ["en", "es"] as Lang[])
  for (const dark of [false, true]) {
    const look = `${l}-${dark ? "dark" : "light"}`;
    for (const hash of ["models", "memory", "voice", "privacy"])
      test(`${hash} ${look}`, async ({ page }) => {
        const b = await open(page, "settings", { lang: l, dark, hash, size: [800, 600], world: world(l) });
        await page.waitForTimeout(400);
        await page.screenshot({ path: `${out}/${hash}-${look}.png` });
        expect(b.errors).toEqual([]);
      });
    test(`ask ${look}`, async ({ page }) => {
      const b = await open(page, "index", { lang: l, dark });
      const app = JSON.parse(readFileSync(new URL(`../../locales/${l}.json`, import.meta.url), "utf8"));
      await b.emit("agent", { kind: "ack", label: app.labels.waiting });
      const click = texts(l).act_click!.replace("{x}", l === "en" ? "Send application" : "Enviar solicitud");
      await b.emit("agent", { kind: "confirm", id: 7, risk: "Send", title: b.t("confirm_send"), detail: b.t("confirm_where", { action: click, app: "Safari" }) });
      await page.waitForTimeout(500);
      await page.screenshot({ path: `${out}/ask-${look}.png`, omitBackground: true });
    });
  }

// La tarjeta que se ve al compartir el enlace: la misma cabeza que abre el sitio.
const file = (p: string) => readFileSync(new URL(`../../${p}`, import.meta.url));
for (const l of ["en", "es"])
  test(`og ${l}`, async ({ page }) => {
    const t = JSON.parse(file(`site/text/${l}.json`).toString());
    await page.setViewportSize({ width: 1200, height: 630 });
    await page.setContent(`<style>
      @font-face { font-family: A; src: url(data:font/woff2;base64,${file("app/src/fonts/archivo.woff2").toString("base64")}); font-weight: 100 900; font-stretch: 62% 125% }
      body { margin: 0; height: 630px; position: relative; font-family: A; background: linear-gradient(#fcfcfb 441px, #fbcb18 441px); color: #151615; overflow: hidden }
      h1 { margin: 0; padding: 44px 64px; font: 700 104px/0.98 A; font-stretch: 118%; letter-spacing: -0.035em } span { display: block }
      i { position: absolute; left: 0; top: 318px; height: 246px; width: 760px; background: #151615 }
      svg { position: absolute; left: 759px; top: 318px; height: 246px; width: 377px; fill: #151615 } circle { fill: #fbcb18 }
      b { position: absolute; left: 64px; top: 402px; color: #f6f7f5; font: 700 64px/1.2 A; font-stretch: 112%; letter-spacing: -0.02em }
    </style><h1><span>${t.h1a}</span><span>${t.h1b}</span></h1><i></i><svg viewBox="0 0 66 43"><path d="M0 0C28 0 48 9 66 21C48 34 28 43 0 43z"/><circle cx="21" cy="21.5" r="10"/></svg><b>Benteveo</b>`);
    await page.evaluate(() => document.fonts.load("700 20px A"));
    await page.screenshot({ path: `${out}/og-${l}.png`, scale: "css" });
  });
test("icon", async ({ page }) => {
  await page.setViewportSize({ width: 180, height: 180 });
  await page.setContent(`<style>body { margin: 0; background: #fcfcfb } svg { display: block; width: 180px; height: 180px }</style>${file("assets/icon.svg")}`);
  await page.screenshot({ path: `${out}/icon.png`, scale: "css" });
});
