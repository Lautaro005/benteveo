import { expect, test, type Page } from "@playwright/test";
import { defaults, type Lang, LOOKS, open, sound } from "./fake";

const work = async (b: Awaited<ReturnType<typeof open>>) => {
  await b.emit("agent", { kind: "ack", label: "Pensando" });
  await b.emit("agent", { kind: "context", used: 3120, total: 65536, known: true, parts: { rules: 1020, screen: 1700, memory: 60, task: 290, reply: 50 }, folded: 0 });
  await b.emit("agent", { kind: "cursor", to: null, label: "Tocando Nueva carpeta" });
};
const ask = { kind: "confirm", id: 7, risk: "Delete", title: "Voy a borrar algo", detail: "Mover «apuntes.txt» a la papelera, en Finder" };
const long = "Encontré esto en la página. ".repeat(60);

for (const [lang, dark] of LOOKS) {
    test(`estados de la barra (${lang}, ${dark ? "oscuro" : "claro"})`, async ({ page }, info) => {
      const b = await open(page, "index", { lang, dark });
      const shot = (n: string) => page.screenshot({ path: info.outputPath(`${n}.png`), omitBackground: true });
      await sound(page, b.errors);
      await shot("1-reposo");
      await work(b);
      await expect(page.getByText("Tocando Nueva carpeta")).toBeVisible();
      await sound(page, b.errors);
      await shot("2-trabajando");
      await b.emit("agent", ask);
      await sound(page, b.errors);
      await shot("3-pregunta");
      await b.emit("agent", { kind: "released", text: "" });
      await b.emit("agent", { kind: "cursor", to: null, label: "x" });
      await sound(page, b.errors);
      await shot("4-suelto");
      await b.emit("agent", { kind: "end", ok: true, stopped: false, text: long });
      await sound(page, b.errors);
      await shot("5-respuesta-larga");
    });
  }

test("escribe, manda y vacía el campo", async ({ page }) => {
  const b = await open(page, "index");
  const input = page.getByRole("textbox");
  await input.fill("Creá una carpeta");
  await input.press("Enter");
  expect(await b.calls("ask")).toMatchObject([{ text: "Creá una carpeta", guide: false }]);
  await expect(input).toHaveValue("");
  await page.getByRole("button", { name: b.t("guide") }).click();
  await page.getByRole("textbox", { name: b.t("ask_guide") }).fill("dónde está Exportar");
  await page.getByRole("button", { name: b.t("send") }).click();
  expect((await b.calls("ask"))[1]).toMatchObject({ guide: true });
  await input.press("Escape");
  expect(await b.calls("close")).toHaveLength(1);
});

const maskLine = (page: Page, below: number) => page.evaluate((b) => innerHeight - b - document.querySelector(".mask")!.getBoundingClientRect().bottom, below);
test("el antifaz no se mueve cuando crecen la ceja y el pecho", async ({ page }) => {
  const b = await open(page, "index");
  const sizes = () => b.calls("size");
  await expect.poll(async () => (await sizes()).at(-1)).toEqual({ above: 56, below: 5 });
  await work(b);
  await expect.poll(async () => (await sizes()).at(-1)).toEqual({ above: 56, below: 42 });
  await expect.poll(() => maskLine(page, 42)).toBeCloseTo(0, 0);
  await b.emit("agent", ask);
  await expect.poll(async () => (await sizes()).at(-1).above).toBeGreaterThan(150);
  await expect.poll(() => maskLine(page, 42)).toBeCloseTo(0, 0);
  await b.emit("agent", { kind: "end", ok: true, stopped: false, text: long });
  await expect.poll(async () => (await sizes()).at(-1).below).toBe(5);
  await expect.poll(() => maskLine(page, 5)).toBeCloseTo(0, 0);
  expect((await sizes()).at(-1).above).toBeLessThanOrEqual(380);
});

test("un Enter de más no autoriza nada", async ({ page }) => {
  const b = await open(page, "index");
  await work(b);
  await b.emit("agent", ask);
  await expect(page.getByRole("button", { name: b.t("deny"), exact: true })).toBeFocused();
  await page.keyboard.press("Enter");
  expect(await b.calls("answer")).toEqual([{ id: 7, yes: false }]);
  await page.getByRole("button", { name: b.t("allow"), exact: true }).click();
  expect((await b.calls("answer"))[1]).toEqual({ id: 7, yes: true });
});

test("a quien está corrigiendo no se le saca el foco", async ({ page }) => {
  const b = await open(page, "index");
  await work(b);
  await page.getByRole("textbox").click();
  expect(await b.calls("hold")).toHaveLength(1);
  await page.getByRole("textbox").fill("mejor otra");
  await b.emit("agent", ask);
  await expect(page.getByRole("textbox")).toBeFocused();
});

test("frenar, soltar y seguir", async ({ page }) => {
  const b = await open(page, "index");
  await work(b);
  await b.emit("agent", { kind: "released", text: "" });
  await expect(page.getByText(b.t("in_control"))).toBeVisible();
  await page.getByRole("button", { name: b.t("resume") }).click();
  expect(await b.calls("resume")).toHaveLength(1);
  await page.getByRole("button", { name: b.t("stop") }).click();
  expect(await b.calls("stop")).toHaveLength(1);
});

for (const lang of ["es", "en"] as Lang[])
  test(`el contexto se detalla al pasar el mouse y con el teclado (${lang})`, async ({ page }, info) => {
    const b = await open(page, "index", { lang });
    await work(b);
    await b.emit("agent", { kind: "recall", facts: ["se llama Ana", "la facu es la carpeta Derecho 2026"] });
    const ring = page.getByRole("meter");
    const bottom = () => page.evaluate(() => innerHeight - document.querySelector(".mask")!.getBoundingClientRect().bottom);
    await expect.poll(bottom).toBe(42);
    await expect(page.locator(".spent")).toHaveCount(0);
    await ring.hover();
    // En la app la barra crece hacia arriba y el anillo queda debajo del mouse; acá hay que seguirlo.
    await expect.poll(() => page.viewportSize()!.height).toBeGreaterThan(150);
    await ring.hover();
    const spent = page.locator(".spent");
    await expect(spent).toContainText(lang === "es" ? "3120 de 65.536" : "3,120 of 65,536");
    await expect(spent).toContainText(`${b.t("ctx_screen")}1`);
    await expect(spent).toContainText("la facu es la carpeta Derecho 2026");
    await expect(ring).toHaveAttribute("aria-valuetext", lang === "es" ? "3120 de 65.536" : "3,120 of 65,536");
    expect(await bottom(), "el antifaz no se corre").toBe(42);
    await sound(page, b.errors);
    await page.screenshot({ path: info.outputPath("contexto.png"), omitBackground: true });
    await page.mouse.move(5, 5);
    await expect(spent).toHaveCount(0);
    await ring.focus();
    await expect(spent).toBeVisible();
    // Una pregunta no se tapa, y al terminar no queda nada abierto.
    await b.emit("agent", ask);
    await expect(page.getByRole("alertdialog")).toBeVisible();
    await ring.focus();
    await b.emit("agent", { kind: "context", used: 9000, total: 12288, known: false, parts: { rules: 1020, screen: 5000, memory: 0, task: 2930, reply: 50 }, folded: 14 });
    await expect(spent).toContainText(b.t("ctx_folded", { n: 14 }));
    await sound(page, b.errors);
    await page.screenshot({ path: info.outputPath("contexto-pregunta.png"), omitBackground: true });
    await b.emit("agent", { kind: "end", ok: true, stopped: false, text: "" });
    await expect(page.locator(".brow")).toHaveCount(0);
  });

test("lo que se le pide recordar se contesta sin indicador de contexto", async ({ page }) => {
  const b = await open(page, "index");
  await work(b);
  await b.emit("agent", { kind: "end", ok: true, stopped: false, text: "Listo" });
  await expect(page.getByRole("meter")).toBeVisible();
  await page.getByRole("textbox").fill("acordate de que me llamo Ana");
  await page.keyboard.press("Enter");
  await b.emit("agent", { kind: "end", ok: true, stopped: false, text: "Anotado: me llamo Ana" });
  await expect(page.getByText("Anotado: me llamo Ana")).toBeVisible();
  await expect(page.getByRole("meter")).toHaveCount(0);
});

test("con un modelo de afuera dice qué datos de la memoria recibe", async ({ page }) => {
  const b = await open(page, "index", { world: { status: { ...defaults.status, outside: "Anthropic", shares: true } } });
  await expect(page.getByRole("img", { name: b.t("sends_memory", { x: "Anthropic" }) })).toBeVisible();
  await work(b);
  await b.emit("agent", { kind: "recall", facts: ["se llama Ana"] });
  await expect(page.getByRole("img", { name: b.t("sends_facts", { x: "Anthropic", l: "se llama Ana" }) })).toBeVisible();
  // El pedido siguiente empieza de cero.
  await b.emit("agent", { kind: "ack", label: "Pensando" });
  await expect(page.getByRole("img", { name: b.t("sends_memory", { x: "Anthropic" }) })).toBeVisible();
});

test("avisa lo que falta y cuándo la pantalla sale de la compu", async ({ page }) => {
  const b = await open(page, "index", { world: { status: { ...defaults.status, ax: false, screen: false } } });
  await expect(page.getByRole("img", { name: b.t("eye_off") })).toBeVisible();
  await sound(page, b.errors);
  await page.getByRole("button", { name: b.t("open_settings") }).click();
  expect(await b.calls("permission")).toEqual([{ which: "ax" }]);
  await b.emit("status", { ...defaults.status, model: null, slot: null });
  await sound(page, b.errors);
  await page.getByRole("button", { name: b.t("need_model_go") }).click();
  expect(await b.calls("show")).toEqual([{ what: "settings", section: "models" }]);
  await b.emit("status", { ...defaults.status, outside: "Anthropic" });
  await expect(page.getByRole("img", { name: b.t("sends_to", { x: "Anthropic" }) })).toBeVisible();
  await sound(page, b.errors);
  // El que decide corre acá, pero el que mira la imagen no.
  await b.emit("status", { ...defaults.status, looks: "Google" });
  await expect(page.getByRole("img", { name: b.t("sends_look", { x: "Google" }) })).toBeVisible();
});

test("el borrador vuelve si se tocó afuera, y no si se cerró", async ({ page }) => {
  const b = await open(page, "index");
  const input = page.getByRole("textbox");
  await input.fill("a medio escribir");
  await b.emit("closed", true);
  await b.emit("open", defaults.status);
  await expect(input).toHaveValue("a medio escribir");
  await expect(input).toBeFocused();
  await expect.poll(() => b.calls("painted")).toHaveLength(1);
  await b.emit("closed", false);
  await expect(input).toHaveValue("");
  await b.emit("draft", "Abrí la Calculadora");
  await expect(input).toHaveValue("Abrí la Calculadora");
});

const quiet = { on: false, hearing: false, thinking: false, speaking: false, heard: null, note: null, problem: null };
for (const lang of ["es", "en"] as Lang[])
  test(`estados de la voz (${lang})`, async ({ page }, info) => {
    const b = await open(page, "index", { lang, dark: lang === "en" });
    const shot = (n: string) => page.screenshot({ path: info.outputPath(`${n}.png`), omitBackground: true });
    const mic = page.getByRole("button", { name: b.t("mic"), exact: true });
    await mic.click();
    expect(await b.calls("voice_listen")).toEqual([{ on: true, guide: false }]);
    await b.emit("voice", { ...quiet, on: true });
    await expect(mic).toHaveAttribute("aria-pressed", "true");
    await expect.poll(async () => (await b.calls("size")).at(-1)).toEqual({ above: 56, below: 42 });
    await b.emit("level", 0.8);
    await expect(page.locator(".level")).toHaveAttribute("style", /--l: 0.8/);
    await expect(page.locator(".foot")).toContainText(b.t("listening"));
    await sound(page, b.errors);
    await shot("voz-1-escuchando");
    // Cambiar a «Mostrame» con el micrófono abierto vale para lo próximo que diga.
    await page.getByRole("button", { name: b.t("guide") }).click();
    expect((await b.calls("voice_listen")).at(-1)).toEqual({ on: true, guide: true });
    await page.getByRole("button", { name: b.t("guide") }).click();
    await b.emit("voice", { ...quiet, on: true, thinking: true });
    await expect(page.locator(".foot")).toContainText(b.t("understanding"));
    const heard = lang === "es" ? "Creá una carpeta que se llame Impuestos" : "Create a folder called Taxes";
    await b.emit("voice", { ...quiet, on: true, heard });
    await work(b);
    await expect(page.getByText(b.t("heard", { x: heard }))).toBeVisible();
    await sound(page, b.errors);
    await shot("voz-2-trabajando");
    await b.emit("agent", ask);
    await b.emit("voice", { ...quiet, on: true, heard: lang === "es" ? "Sí" : "Yes", note: lang === "es" ? "Eso confirmalo vos, con el mouse o el teclado." : "You have to confirm that one yourself, with the mouse or the keyboard." });
    await sound(page, b.errors);
    await shot("voz-3-pregunta");
    await b.emit("agent", { kind: "end", ok: true, stopped: false, text: lang === "es" ? "Listo, creé la carpeta Impuestos." : "Done, I created the folder Taxes." });
    await b.emit("voice", { ...quiet, speaking: true, heard });
    await expect(page.locator(".foot")).toContainText(b.t("reading"));
    await sound(page, b.errors);
    await shot("voz-4-leyendo");
    await page.getByRole("button", { name: b.t("hush") }).click();
    expect(await b.calls("voice_hush")).toHaveLength(1);
    for (const problem of ["mic", "ear", "device"] as const) {
      await b.emit("closed", false);
      await b.emit("voice", { ...quiet, problem });
      await expect(page.getByRole("heading", { name: b.t(`need_${problem}`) })).toBeVisible();
      await sound(page, b.errors);
      await shot(`voz-5-${problem}`);
    }
  });

test("al escribir se calla, y apagar el micrófono lo apaga", async ({ page }) => {
  const b = await open(page, "index");
  await b.emit("voice", { ...quiet, on: true, speaking: true });
  await page.getByRole("textbox").fill("no");
  expect(await b.calls("voice_hush")).toHaveLength(1);
  await b.emit("voice", { ...quiet, on: true });
  await page.getByRole("button", { name: b.t("mic_off") }).last().click();
  expect((await b.calls("voice_listen")).at(-1)).toEqual({ on: false, guide: false });
  await b.emit("voice", { ...quiet, problem: "mic" });
  await page.getByRole("button", { name: b.t("open_settings") }).click();
  expect(await b.calls("permission")).toEqual([{ which: "mic" }]);
  await b.emit("voice", { ...quiet, problem: "ear" });
  await page.getByRole("button", { name: b.t("need_ear_go") }).click();
  expect(await b.calls("show")).toEqual([{ what: "settings", section: "voice" }]);
});
