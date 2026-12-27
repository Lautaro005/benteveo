#!/usr/bin/env node
// Arma el sitio en site/dist, en inglés y en español. Sin dependencias.
//   node site/build.mjs
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, "..");
const OUT = join(HERE, "dist");
const REPO = "https://github.com/Lautaro005/benteveo";
const URL = "https://lautaro005.github.io/benteveo/";
const COMMAND = `curl -fsSL ${URL}install.sh | sh`;
const LANGS = ["en", "es"];
const read = (...p) => readFileSync(join(...p), "utf8");
const texts = Object.fromEntries(LANGS.map((l) => [l, JSON.parse(read(HERE, "text", `${l}.json`))]));
const die = (m) => {
  console.error(`sitio: ${m}`);
  process.exit(1);
};

for (const k of new Set(LANGS.flatMap((l) => Object.keys(texts[l])))) for (const l of LANGS) if (!texts[l][k]) die(`falta «${k}» en ${l}.json`);

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const slug = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

/** Lo justo de Markdown para la guía, los cambios y las políticas. */
export function markdown(src) {
  const toc = [];
  const inline = (s) =>
    esc(s)
      .split(/(`[^`]+`)/)
      .map((p) => (p.startsWith("`") ? `<code>${p.slice(1, -1)}</code>` : p.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, '<a href="$2">$1</a>').replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")))
      .join("");
  const cells = (l) => l.replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim()));
  const blocks = src.trim().split(/(^```[\s\S]*?^```$)/m).flatMap((b) => (b.startsWith("```") ? [b] : b.trim().split(/\n{2,}/).filter(Boolean)));
  const out = blocks.map((b) => {
    const lines = b.split("\n");
    if (b.startsWith("```")) return `<pre tabindex="0"><code>${esc(lines.slice(1, -1).join("\n"))}</code></pre>`;
    const h = /^(#{2,4}) (.+)$/.exec(b);
    if (h) {
      const id = slug(h[2]);
      if (h[1].length === 2) toc.push([id, h[2]]);
      return `<h${h[1].length} id="${id}">${inline(h[2])}</h${h[1].length}>`;
    }
    if (/^(- |\d+\. )/.test(b)) {
      const tag = b.startsWith("- ") ? "ul" : "ol";
      return `<${tag}>${b.split(/\n(?=- |\d+\. )/).map((i) => `<li>${inline(i.replace(/^(- |\d+\. )/, "").replace(/\n\s*/g, " "))}</li>`).join("")}</${tag}>`;
    }
    if (b.startsWith("|")) {
      const [head, , ...rows] = lines;
      return `<div class="table" tabindex="0"><table><thead><tr>${cells(head).map((c) => `<th scope="col">${c}</th>`).join("")}</tr></thead><tbody>${rows.map((r) => `<tr>${cells(r).map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`;
    }
    return `<p>${inline(lines.join(" "))}</p>`;
  });
  return { html: out.join("\n"), toc };
}

/** De un texto con partes «### English» y «### Español» (o con ##), la del idioma. */
const part = (src, l) => {
  const all = src.split(/^#{2,3} (English|Español)\s*$/m);
  const i = all.indexOf(l === "en" ? "English" : "Español");
  return i < 0 ? die("falta una parte en un texto en dos idiomas") : all[i + 1].trim();
};
const changelog = (l) =>
  read(ROOT, "CHANGELOG.md")
    .split(/^(?=## \[)/m)
    .slice(1)
    .map((v) => {
      const [, version, date] = /^## \[([^\]]+)\] - (\S+)/.exec(v) ?? die("CHANGELOG.md: una versión sin fecha");
      return `## ${version}\n\n${new Date(`${date}T12:00:00Z`).toLocaleDateString(l === "en" ? "en-US" : "es-AR", { dateStyle: "long", timeZone: "UTC" })}\n\n${part(v, l).replace(/^#### /gm, "### ")}`;
    })
    .join("\n\n");

const sources = {
  docs: (l) => read(HERE, "pages", l, "docs.md"),
  privacy: (l) => read(HERE, "pages", l, "privacy.md"),
  changelog,
  security: (l) => part(read(ROOT, "SECURITY.md"), l).replace(/^### /gm, "## "),
};

rmSync(OUT, { recursive: true, force: true });
mkdirSync(join(OUT, "es"), { recursive: true });
for (const f of ["site.css", "site.js", "theme.js"]) cpSync(join(HERE, f), join(OUT, f));
cpSync(join(HERE, "media"), join(OUT, "media"), { recursive: true });
cpSync(join(ROOT, "app/src/fonts"), join(OUT, "fonts"), { recursive: true });
cpSync(join(ROOT, "assets/icon.svg"), join(OUT, "icon.svg"));
// El ícono sin el margen que pide macOS, para ponerlo al lado de un texto.
writeFileSync(join(OUT, "mark.svg"), read(ROOT, "assets/icon.svg").replace('viewBox="0 0 1024 1024"', 'viewBox="100 100 824 824"'));
cpSync(join(ROOT, "install.sh"), join(OUT, "install.sh"));
writeFileSync(join(OUT, ".nojekyll"), "");
const stamp = createHash("sha256").update(["site.css", "site.js", "theme.js"].map((f) => read(HERE, f)).join("")).digest("hex").slice(0, 8);

const layout = read(HERE, "layout.html");
const numbers = JSON.parse(read(HERE, "numbers.json"));
const pages = [];

function page(l, file, { title, description, body }) {
  const t = texts[l];
  const up = l === "en" ? "" : "../";
  const own = ["index.html", "404.html"].includes(file) ? "" : file;
  const at = (x) => URL + (x === "en" ? "" : `${x}/`) + own;
  const vars = {
    ...t, ...numbers,
    title, description, up, own, stamp, command_html: esc(COMMAND).replace(/(\w)\/(?=\w)/g, "$1/<wbr>"), repo: REPO,
    here: at(l), en: at("en"), es: at("es"), og: `${URL}media/og-${l}.png`,
    other_href: `${l === "en" ? "es/" : "../"}${own || (l === "en" ? "" : "./")}`,
    texts: JSON.stringify(Object.fromEntries(Object.entries(t).filter(([k]) => /^(bar_|try_|cop|theme_|play|pause)/.test(k)))).replace(/</g, "\\u003c"),
  };
  // Dos vueltas: un texto puede llevar un número adentro.
  const fill = (s) =>
    s
      .replace(/\{\{icon:([a-z-]+)\}\}/g, (_, n) => read(HERE, "icons", `${n}.svg`).trim())
      .replace(/\{\{\{(\w+)\}\}\}/g, (_, k) => vars[k] ?? die(`${file}: no existe {{{${k}}}}`))
      .replace(/\{\{(\w+)(?::(\w+))?\}\}/g, (_, k, x) => esc(String(vars[k] ?? die(`${file}: no existe {{${k}}}`)).replace("{x}", x ? vars[x] : "{x}")));
  const html = fill(fill(layout.replace("{{body}}", () => body)));
  writeFileSync(join(OUT, l === "en" ? file : join(l, file)), html);
  pages.push([l, file, html]);
}

const home = read(HERE, "home.html");
for (const l of LANGS) {
  const t = texts[l];
  page(l, "index.html", { title: t.title, description: t.description, body: home });
  for (const [name, source] of Object.entries(sources)) {
    const { html, toc } = markdown(source(l));
    const index = toc.length > 2 ? `<nav class="toc" aria-label="${esc(t.toc)}"><ul>${toc.map(([id, h]) => `<li><a href="#${id}">${esc(h)}</a></li>`).join("")}</ul></nav>` : "";
    page(l, `${name}.html`, {
      title: `${t[`${name}_title`]} | Benteveo`, description: t[`${name}_description`],
      body: `<main id="main" class="read"><h1>${esc(t[`${name}_title`])}</h1>${index}<article>\n${html}\n</article></main>`,
    });
  }
  writeFileSync(join(OUT, l === "en" ? "" : l, "docs.md"), `# ${t.docs_title}\n\n${sources.docs(l)}`);
}
// La de error vive en cualquier dirección: necesita rutas completas.
const lost = texts.en;
page("en", "404.html", { title: `${lost.lost_title} | Benteveo`, description: lost.lost_p, body: `<main id="main" class="read lost"><h1>${lost.lost_title}</h1><article><p>${lost.lost_p}</p><p><a class="b" href="./">${lost.lost_go}</a></p></article></main>` });
const lostFile = join(OUT, "404.html");
writeFileSync(lostFile, readFileSync(lostFile, "utf8").replace('<meta charset="utf-8">', `<meta charset="utf-8">\n<base href="${new globalThis.URL(URL).pathname}">\n<meta name="robots" content="noindex">`).replace(/<link rel="(canonical|alternate)"[^>]*>\n/g, ""));

const listed = pages.filter(([, f]) => f !== "404.html");
writeFileSync(join(OUT, "sitemap.xml"), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${listed.map(([l, f]) => `<url><loc>${URL}${l === "en" ? "" : "es/"}${f === "index.html" ? "" : f}</loc></url>`).join("\n")}\n</urlset>\n`);
writeFileSync(join(OUT, "llms.txt"), read(HERE, "llms.txt").replaceAll("{{url}}", URL).replaceAll("{{repo}}", REPO).replaceAll("{{command}}", COMMAND));

// Lo que no puede salir: claves sin reemplazar, rayas y enlaces rotos.
const files = new Set(readdirSync(OUT, { recursive: true }).map((f) => f.split("\\").join("/")));
for (const [l, f, html] of pages) {
  const from = l === "en" ? f : `${l}/${f}`;
  if (/\{\{/.test(html)) die(`${from}: quedó una clave sin reemplazar`);
  if (/[—–]/.test(html)) die(`${from}: tiene una raya`);
  for (const [, link] of html.matchAll(/(?:href|src|poster)="([^"]+)"/g)) {
    if (/^(https?:|data:|mailto:)/.test(link)) continue;
    const [path, id] = link.split("#");
    let to = posix.normalize(posix.join(posix.dirname(from), path.split("?")[0] || (path === "" ? posix.basename(from) : ".")));
    if (f === "404.html" && path === new globalThis.URL(URL).pathname) continue;
    if (to === "." || to === "./") to = "index.html";
    if (to.endsWith("/") || LANGS.includes(to)) to = posix.join(to, "index.html");
    if (!files.has(to)) die(`${from}: el enlace ${link} no lleva a ningún lado`);
    if (id && to.endsWith(".html") && !readFileSync(join(OUT, to), "utf8").includes(`id="${id}"`)) die(`${from}: no existe #${id} en ${to}`);
  }
}
if (!existsSync(join(OUT, "install.sh"))) die("falta install.sh");
console.log(`sitio: ${pages.length} páginas en site/dist`);
