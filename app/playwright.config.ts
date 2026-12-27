import { defineConfig } from "@playwright/test";
import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

// Si ya hay un Chromium de Playwright en la compu se usa ese, sea la versión que sea: no baja otro.
const cache = join(homedir(), "Library/Caches/ms-playwright");
const shell = existsSync(cache) ? readdirSync(cache).filter((d) => d.startsWith("chromium_headless_shell-")).sort().at(-1) : undefined;
const path = shell && join(cache, shell, "chrome-headless-shell-mac-arm64/chrome-headless-shell");

export default defineConfig({
  testDir: "tests",
  fullyParallel: true,
  workers: 4,
  timeout: 15_000,
  expect: { timeout: 3_000 },
  reporter: "line",
  use: { baseURL: "http://localhost:4173", deviceScaleFactor: 2, launchOptions: path && existsSync(path) ? { executablePath: path } : {} },
  webServer: { command: "npx vite build && npx vite preview", url: "http://localhost:4173/index.html", reuseExistingServer: false },
});
