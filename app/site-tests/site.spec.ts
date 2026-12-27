import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const LANGS = ["en", "es"] as const;
const text = (l: string): Record<string, string> => JSON.parse(readFileSync(new URL(`../../site/text/${l}.json`, import.meta.url), "utf8"));
const home = (l: string) => (l === "en" ? "./" : "es/");
const PAGES = ["", "docs.html", "changelog.html", "privacy.html", "security.html"];
const SIZES = { phone: [390, 844], tablet: [768, 1024], desktop: [1440, 900] } as const;
const COMMAND = "curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh";

async function go(page: Page, url: string, size: keyof typeof SIZES = "desktop", dark = false) {
  const errors: string[] = [];
  page.on("console", (m) => ["error", "warning"].includes(m.type()) && errors.push(m.text()));
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("request", (r) => new URL(r.url()).host === "localhost:4180" || r.url().startsWith("data:") || errors.push(`pide afuera: ${r.url()}`));
  await page.setViewportSize({ width: SIZES[size][0], height: SIZES[size][1] });
  await page.emulateMedia({ colorScheme: dark ? "dark" : "light" });
  await page.goto(url);
  await page.evaluate(() => document.fonts.ready);
  return errors;
}

for (const l of LANGS)
  for (const p of PAGES)
    for (const [i, size] of (Object.keys(SIZES) as (keyof typeof SIZES)[]).entries())
      for (const dark of p === "" ? [false, true] : [i % 2 === 1])
        test(`${l}/${p || "inicio"} ${size} ${dark ? "oscuro" : "claro"}`, async ({ page }) => {
          await page.emulateMedia({ reducedMotion: "reduce" }); // quieta: así se mide el contraste de todo
          const errors = await go(page, home(l) + p, size, dark);
          const r = await new AxeBuilder({ page }).analyze();
          expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ") + " " + (n.any[0]?.message ?? "")).join(" | ")}`)).toEqual([]);
          expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), "scroll horizontal").toBe(0);
          const small = await page.locator("button:visible, header a:visible, footer nav a:visible").evaluateAll((e) => e.filter((x) => x.getBoundingClientRect().height < 44).map((x) => x.textContent));
          expect(small, "muy chico para un dedo").toEqual([]);
          expect(await page.locator("h1").count()).toBe(1);
          expect(errors).toEqual([]);
        });

for (const l of LANGS) {
  const t = text(l);
  test(`${l}: la cabeza entra en la pantalla con el comando a la vista`, async ({ page }) => {
    for (const size of ["desktop", "phone"] as const) {
      await go(page, home(l), size);
      const b = await page.locator(".hero [data-copy]").boundingBox();
      expect(b!.y + b!.height).toBeLessThan(SIZES[size][1]);
    }
    await go(page, home(l));
    const b = await page.locator(".hero").boundingBox();
    expect(b!.y + b!.height).toBeLessThanOrEqual(901);
  });

  test(`${l}: copiar`, async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await go(page, home(l));
    for (const id of ["cmd", "cmd2"]) {
      await page.evaluate(() => navigator.clipboard.writeText("x"));
      await page.locator(`[data-copy=${id}]`).click();
      await expect(page.locator(`[data-copy=${id}]`)).toContainText(t.copied!);
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(COMMAND);
    }
  });

  test(`${l}: pedirle el otro tema toca el botón de verdad`, async ({ page }) => {
    const errors = await go(page, home(l));
    await page.getByRole("button", { name: t.try_dark }).click();
    await expect(page.locator("#bar-typed")).toHaveText(t.try_dark!);
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await expect(page.locator("#bar-title")).toHaveText(t.bar_dark!);
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await expect(page.getByRole("button", { name: t.try_light })).toBeVisible();
    expect(errors).toEqual([]);
  });

  test(`${l}: instalar pregunta antes, y «no» no copia nada`, async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await go(page, home(l));
    await page.evaluate(() => navigator.clipboard.writeText("x"));
    const run = page.getByRole("button", { name: t.try_install });
    await run.click();
    const no = page.locator("#bar-no");
    await expect(no).toBeFocused();
    await expect(page.locator("#bar-now")).toHaveText(t.bar_waiting!);
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("x");
    await no.click();
    await expect(page.locator("#bar-title")).toHaveText(t.bar_refused!);
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("x");
    await run.click();
    await page.locator("#bar-do").click();
    await expect(page.locator("#bar-title")).toHaveText(t.bar_copied!);
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(COMMAND);
    await page.locator("#bar-stop").click();
    await expect(page.locator("#bar")).toBeHidden();
    await expect(run).toBeFocused();
  });
}

test("si el navegador no deja copiar, lo dice y deja el comando seleccionado", async ({ page }) => {
  await page.addInitScript(() => (navigator.clipboard.writeText = () => Promise.reject(new Error("no"))));
  await go(page, home("en"));
  await page.locator("[data-copy=cmd]").click();
  await expect(page.locator(".hero-cmd [role=status]")).toHaveText(text("en").copy_failed!);
  expect(await page.evaluate(() => getSelection()!.toString())).toContain("install.sh");
});

test("frenar: se explica, y frena con el botón, con Esc y al mover el mouse", async ({ page }) => {
  const t = text("es");
  await go(page, home("es"));
  await page.getByRole("button", { name: t.try_stop }).click();
  await expect(page.locator("#bar-text")).toHaveText(t.bar_how!);
  await expect(page.locator("#spot")).toBeVisible();
  await page.mouse.move(300, 300, { steps: 8 }); // enseñando no se suelta: hay que ir hasta el botón
  await expect(page.locator("#bar-stop")).toHaveText(t.bar_stop!);
  await page.locator("#bar-stop").click();
  await expect(page.locator("#bar-now")).toHaveText(t.bar_stopped!);
  await expect(page.locator("#spot")).toBeHidden();

  await page.getByRole("button", { name: t.try_stop }).focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("#bar-text")).toHaveText(t.bar_how!);
  await page.keyboard.press("Escape");
  await expect(page.locator("#bar-now")).toHaveText(t.bar_stopped!);
  await page.keyboard.press("Escape");
  await expect(page.locator("#bar")).toBeHidden();
  await expect(page.getByRole("button", { name: t.try_stop })).toBeFocused();

  await page.getByRole("button", { name: t.try_dark }).click();
  await page.waitForTimeout(560);
  await page.mouse.move(700, 200, { steps: 6 });
  await expect(page.locator("#bar-now")).toHaveText(t.bar_control!);
  await expect(page.locator("html")).not.toHaveAttribute("data-theme", "dark");
  await page.getByRole("button", { name: t.bar_continue }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
});

test("con menos movimiento no anima nada y se lee todo", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await go(page, home("en"));
  await page.locator(".speed").scrollIntoViewIfNeeded();
  await page.waitForTimeout(300);
  expect(await page.evaluate(() => document.getAnimations().filter((a) => a.playState === "running").length)).toBe(0);
  expect(await page.locator(".film video").evaluate((v: HTMLVideoElement) => v.paused)).toBe(true);
  for (const h of await page.locator(".band h3, .name h3").all()) await expect(h).toBeVisible();
  await page.getByRole("button", { name: text("en").try_dark }).click();
  await expect(page.locator("#bar-title")).toHaveText(text("en").bar_dark!);
});

test("las tres bandas: una frase por vez, y al final el pájaro", async ({ page }) => {
  await go(page, home("en"));
  const at = (k: number) =>
    page.evaluate(async (k) => {
      const e = document.querySelector<HTMLElement>(".bands")!;
      scrollTo(0, e.offsetTop + (e.offsetHeight - innerHeight) * k);
      await new Promise((r) => setTimeout(r, 120));
      const seen = (q: string) => Number(getComputedStyle(document.querySelector(q)!).opacity) > 0.9;
      return [".band.brow > div", ".band.mask > div", ".band.chest > div", ".name"].map(seen);
    }, k);
  expect(await at(0.05)).toEqual([true, false, false, false]);
  expect(await at(0.4)).toEqual([false, true, false, false]);
  expect(await at(0.64)).toEqual([false, false, true, false]);
  expect(await at(1)).toEqual([false, false, false, true]);
});

test("pestañas con el teclado", async ({ page }) => {
  await go(page, home("en"));
  const t = text("en");
  await page.getByRole("tab", { name: t.tab_models }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("tab", { name: t.tab_memory })).toBeFocused();
  await expect(page.locator("#p-memory")).toBeVisible();
  await expect(page.locator("#p-models")).toBeHidden();
  await page.keyboard.press("End");
  await expect(page.locator("#p-privacy")).toBeVisible();
});

test("sin JavaScript se lee completa y sin botones muertos", async ({ browser }) => {
  const page = await (await browser.newContext({ javaScriptEnabled: false })).newPage();
  await page.goto("http://localhost:4180/benteveo/");
  await expect(page.locator("#cmd")).toHaveText(COMMAND);
  for (const p of await page.locator(".pane").all()) await expect(p).toBeVisible();
  expect(await page.locator("button:visible").count()).toBe(0);
});

test("cambiar de idioma lleva a la misma página, y una dirección mala ofrece volver", async ({ page }) => {
  await go(page, "privacy.html");
  await page.getByRole("link", { name: "Español" }).click();
  await expect(page).toHaveURL(/\/es\/privacy\.html$/);
  await expect(page.locator("html")).toHaveAttribute("lang", "es");
  await page.getByRole("link", { name: "English" }).click();
  await expect(page).toHaveURL(/\/benteveo\/privacy\.html$/);
  await page.goto("es/no/existe");
  await page.getByRole("main").getByRole("link").click();
  await expect(page).toHaveURL(/\/benteveo\/$/);
});
