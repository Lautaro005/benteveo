import react from "@vitejs/plugin-react";
import { readFileSync } from "node:fs";
import { defineConfig } from "vite";

const csp: string = JSON.parse(readFileSync(new URL("src-tauri/tauri.conf.json", import.meta.url), "utf8")).app.security.csp;

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // Las pruebas corren sobre lo mismo que va en la app, con su misma regla de seguridad.
  preview: { port: 4173, strictPort: true, headers: { "Content-Security-Policy": csp } },
  // La barra, Configuración y la bienvenida son tres ventanas.
  build: { target: "safari17", assetsInlineLimit: 0, rolldownOptions: { input: ["index.html", "settings.html", "welcome.html"] } },
});
