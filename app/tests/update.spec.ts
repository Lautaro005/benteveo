import { expect, test, type Page } from "@playwright/test";
import { defaults, open, sound, type Lang } from "./fake";

const NOTES = "- Entiende mejor los menús de otras apps\n- **Arreglo:** el cursor quedaba tapado por el Dock";
const at = (more: Record<string, unknown>) => ({ update: { ...defaults.update, version: "0.2.0", notes: NOTES, ...more } });
const STATES: [string, Record<string, unknown>][] = [
  ["nada", { version: "", notes: "" }],
  ["buscando", { stage: "looking", version: "", notes: "" }],
  ["última", { stage: "current", version: "", notes: "" }],
  ["ninguna", { stage: "none", version: "", notes: "" }],
  ["sin conexión", { stage: "offline", version: "", notes: "" }],
  ["nueva", { stage: "new" }],
  ["bajando", { stage: "get" }],
  ["armando", { stage: "build", done: 42 }],
  ["lista", { stage: "ready" }],
  ["macOS no dejó", { stage: "ready", error: "swap" }],
  ["falló", { stage: "failed", error: "build" }],
  ["sin espacio", { stage: "failed", error: "space", gigas: 4 }],
  ["faltan herramientas", { stage: "failed", error: "tools" }],
  ["actualizada", { stage: "current", version: "0.1.0", updated: true }],
];
const go = (page: Page, more: Record<string, unknown>, lang: Lang = "es", dark = false) => open(page, "settings", { lang, dark, hash: "about", world: at(more) });

for (const [name, state] of STATES)
  test(`Actualizaciones: ${name}`, async ({ page }, info) => {
    const b = await go(page, state, "es", name === "faltan herramientas");
    await expect(page.getByRole("heading", { name: b.t("updates"), exact: true })).toBeVisible();
    await sound(page, b.errors);
    await page.getByRole("heading", { name: b.t("updates"), exact: true }).scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath(`${name.replaceAll(" ", "-")}.png`) });
    await page.setViewportSize({ width: 640, height: 440 });
    await sound(page, b.errors);
  });

test("busca, actualiza y reinicia", async ({ page }) => {
  const b = await go(page, { version: "", notes: "" }, "en");
  await expect(page.getByText(b.t("updates_never", { x: "0.1.0" }))).toBeVisible();
  await page.getByRole("button", { name: b.t("updates_look") }).click();
  expect(await b.calls("update_look")).toHaveLength(1);
  await b.emit("update", { ...defaults.update, stage: "new", version: "0.2.0", notes: "- Better menus" });
  await expect(page.getByRole("heading", { name: "Benteveo 0.2.0 is out" })).toBeVisible();
  await expect(page.getByRole("listitem").filter({ hasText: "Better menus" })).toBeVisible();
  await page.getByRole("button", { name: b.t("updates_go"), exact: true }).click();
  expect(await b.calls("update_start")).toHaveLength(1);
  await b.emit("update", { ...defaults.update, stage: "build", version: "0.2.0", done: 37 });
  await expect(page.getByRole("progressbar")).toHaveAttribute("value", "37");
  await expect(page.getByRole("button", { name: b.t("updates_go"), exact: true })).toHaveCount(0);
  await b.emit("update", { ...defaults.update, stage: "ready", version: "0.2.0" });
  // Con una tarea en marcha no se reinicia: lo dice y se puede volver a intentar.
  await b.change("w.fail.update_restart = 'updates_busy'");
  await page.getByRole("button", { name: b.t("updates_restart") }).click();
  await expect(page.getByRole("alert")).toHaveText(b.t("updates_busy"));
  await expect(page.getByRole("button", { name: b.t("updates_restart") })).toBeEnabled();
});

test("se puede apagar la búsqueda diaria y copiar el comando", async ({ page }) => {
  const b = await go(page, { stage: "failed", error: "tools" });
  await page.getByRole("switch", { name: b.t("updates_auto") }).click();
  expect(await b.calls("set")).toEqual([{ change: { updates: false } }]);
  await expect(page.locator("code")).toContainText("install.sh | sh");
  await page.getByRole("button", { name: b.t("copy"), exact: true }).click();
  await expect(page.getByRole("button", { name: b.t("copied") })).toBeVisible();
  expect(await b.calls("update_copy")).toHaveLength(1);
});

test("la barra avisa una sola vez y no tapa nada", async ({ page }, info) => {
  const status = { ...defaults.status, news: "0.2.0" };
  const b = await open(page, "index", { world: { status } });
  await expect(page.getByRole("heading", { name: b.t("updates_new", { x: "0.2.0" }) })).toBeVisible();
  await sound(page, b.errors);
  await page.screenshot({ path: info.outputPath("aviso.png") });
  // Lo que se está haciendo manda.
  await b.emit("agent", { kind: "ack", label: "Abriendo Notas" });
  await expect(page.getByRole("heading")).toHaveCount(0);
  await b.emit("agent", { kind: "end", ok: true, stopped: false, text: "" });
  await page.getByRole("button", { name: b.t("later") }).click();
  await expect(page.getByRole("heading")).toHaveCount(0);
  expect(await b.calls("update_seen")).toHaveLength(1);
});
