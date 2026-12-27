import { expect, test } from "@playwright/test";
import { defaults, LANGS, LOOKS, open, sound } from "./fake";

const at = (step: number, more = {}) => ({ settings: { ...defaults.settings, welcome: { step, done: false } }, ...more });
const missing = { ...defaults.status, ax: false, screen: false, mic: "new" as const };

for (const [lang, dark] of LOOKS)
    test(`de punta a punta (${lang}, ${dark ? "oscuro" : "claro"})`, async ({ page }, info) => {
      test.setTimeout(40_000);
      const b = await open(page, "welcome", { lang, dark, world: { status: missing } });
      const title = page.getByRole("heading", { level: 1 });
      const next = page.getByRole("button", { name: b.t("next"), exact: true });
      const look = async (n: string, head: string) => {
        await expect(title).toHaveText(b.t(head));
        await sound(page, b.errors);
        await page.screenshot({ path: info.outputPath(`${n}.png`) });
      };
      await look("1", "w1_title");
      await next.click();
      await look("2", "w2_title");
      await page.getByRole("button", { name: b.t("w2_go") }).click();
      await expect(page.locator(".stops li[data-on]")).toHaveCount(3);
      expect((await b.calls("demo"))[0].stops).toHaveLength(3);
      await sound(page, b.errors);
      await next.click();
      await look("3a", "w3a_title");
      await page.getByRole("button", { name: b.t("open_settings") }).click();
      // El usuario lo da en Ajustes: sigue solo.
      await b.change("w.status.ax = true");
      await look("3b", "w3s_title");
      await page.getByRole("button", { name: b.t("open_settings") }).click();
      await expect(page.getByRole("button", { name: b.t("relaunch") })).toBeVisible();
      await sound(page, b.errors);
      await page.screenshot({ path: info.outputPath("3c.png") });
      expect((await b.calls("permission")).map((x: { which: string }) => x.which)).toEqual(["ax", "screen"]);
      await b.change("w.status.screen = true");
      await look("3d", "w3m_title");
      await page.getByRole("button", { name: b.t("p_allow") }).click();
      expect((await b.calls("permission")).at(-1)).toEqual({ which: "mic" });
      await b.change("w.status.mic = 'yes'");
      await look("3e", "w3_done");
      await next.click();
      await look("4", "w4_title");
      // Antes de elegir se lee dónde corre y qué recibe una empresa.
      await expect(page.locator(".where dd")).toHaveText([b.t("w4_here_text"), b.t("w4_out_text")]);
      await page.getByRole("button", { name: b.t("try"), exact: true }).click();
      await expect(next).toBeVisible();
      await sound(page, b.errors);
      await next.click();
      await look("5", "w5_title");
      await next.click();
      await look("6", "w6_title");
      await page.getByRole("button", { name: b.t("w6_go") }).click();
      expect(await b.calls("draft")).toEqual([{ text: b.t("w6_task") }]);
      await b.emit("agent", { kind: "ack", label: "x" });
      await expect(page.getByText(b.t("w6_running"))).toBeVisible();
      await b.emit("agent", { kind: "end", ok: true, stopped: false, text: "96" });
      await look("7", "w6_done");
      await page.getByRole("button", { name: b.t("w6_end") }).click();
      expect((await b.calls("set")).at(-1)).toEqual({ change: { welcome: { step: 0, done: true } } });
    });

test("al reabrir sigue en el mismo paso y se puede volver", async ({ page }) => {
  const b = await open(page, "welcome", { world: at(2, { status: { ...defaults.status, screen: false } }) });
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(b.t("w3s_title"));
  await expect(page.getByRole("button", { name: b.t("w_5") })).toBeDisabled();
  await page.getByRole("button", { name: b.t("w_1") }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(b.t("w1_title"));
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
});

test("cambia de idioma sin perder el paso", async ({ page }) => {
  await open(page, "welcome");
  await page.getByRole("radio", { name: "English" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Hi. Which language should we use?");
  await expect(page.getByRole("radio", { name: "English" })).toBeChecked();
});

for (const [name, advice, key] of [
  ["dice qué bajar", { gigas: 16, slot: null, name: null, measured: false, download: "NVIDIA Nemotron 3.5 Bolt E4B" }, "w4_llama"],
  ["con poca memoria no recomienda uno local", { gigas: 8, slot: null, name: null, measured: false, download: null }, "w4_others"],
] as const)
  test(`sin modelos: ${name}`, async ({ page }) => {
    const b = await open(page, "welcome", { world: at(3, { advice }) });
    await expect(page.getByText(b.t("w4_none"))).toBeVisible();
    await expect(page.getByRole("button", { name: b.t(key) })).toBeVisible();
    await sound(page, b.errors);
  });

test("si la primera tarea falla, lo dice y deja probar de nuevo", async ({ page }) => {
  const b = await open(page, "welcome", { world: at(5) });
  await b.emit("agent", { kind: "ack", label: "x" });
  await b.emit("agent", { kind: "end", ok: false, stopped: false, text: b.t("trouble_offline") });
  await expect(page.getByRole("alert")).toContainText(b.t("trouble_offline"));
  await expect(page.getByRole("button", { name: b.t("w6_go") })).toBeEnabled();
  await sound(page, b.errors);
});

test("con la ventana al mínimo todo entra", async ({ page }) => {
  for (const step of [0, 1, 3, 4, 5]) {
    const p = await page.context().newPage();
    const b = await open(p, "welcome", { world: at(step), size: [640, 560] });
    await sound(p, b.errors);
    await p.close();
  }
});

test("el aviso de quién recibe los datos se ve entero, sin bajar", async ({ page }) => {
  for (const lang of LANGS)
    for (const size of [[720, 600], [640, 560]] as [number, number][]) {
      const p = await page.context().newPage();
      await open(p, "welcome", { lang, world: at(3), size });
      const [high, room] = await p.locator(".top").evaluate((e) => [e.scrollHeight, e.clientHeight]);
      expect(high, `${lang} ${size}`).toBeLessThanOrEqual(room);
      await p.close();
    }
});

test("si eligió uno de la nube, lo dice antes de seguir", async ({ page }) => {
  const b = await open(page, "welcome", { world: at(3, { status: { ...defaults.status, model: "Haiku 5.5", outside: "Anthropic" } }), size: [640, 560] });
  await expect(page.getByText(b.t("w4_chosen", { x: "Anthropic" }))).toBeVisible();
  await expect(page.getByText(b.t("w4_out_text"))).toBeVisible();
  await sound(page, b.errors);
  await page.getByRole("button", { name: b.t("next"), exact: true }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(b.t("w5_title"));
});

test("la voz es opcional", async ({ page }) => {
  const b = await open(page, "welcome", { world: at(2, { status: { ...defaults.status, mic: "new" } }) });
  await page.getByRole("button", { name: b.t("w3m_skip") }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(b.t("w4_title"));
  expect(await b.calls("permission")).toEqual([]);
});
