import { defineConfig } from "@playwright/test";
import app from "./playwright.config";

/** Las pruebas del sitio: npm run test:site */
export default defineConfig({
  ...app,
  testDir: "site-tests",
  timeout: 30_000,
  use: { ...app.use, baseURL: "http://localhost:4180/benteveo/", deviceScaleFactor: 1 },
  webServer: { command: "node ../site/build.mjs && node ../site/serve.mjs", url: "http://localhost:4180/benteveo/", reuseExistingServer: !process.env.CI },
});
