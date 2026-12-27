#!/usr/bin/env node
// Muestra site/dist como lo hace GitHub Pages: http://localhost:4180/benteveo/
import { createReadStream, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("dist", import.meta.url));
const TYPES = { ".html": "text/html; charset=utf-8", ".css": "text/css", ".js": "text/javascript", ".svg": "image/svg+xml", ".webp": "image/webp", ".png": "image/png", ".mp4": "video/mp4", ".woff2": "font/woff2", ".txt": "text/plain; charset=utf-8", ".md": "text/markdown; charset=utf-8", ".xml": "application/xml" };
const file = (p) => {
  try {
    const s = statSync(p);
    return s.isDirectory() ? file(join(p, "index.html")) : { p, size: s.size };
  } catch {
    return null;
  }
};
createServer((q, r) => {
  const path = normalize(decodeURIComponent(new URL(q.url, "http://x").pathname));
  const hit = path.startsWith("/benteveo/") && file(join(ROOT, path.slice(10)));
  const f = hit || file(join(ROOT, "404.html"));
  const range = /^bytes=(\d+)-(\d*)$/.exec(q.headers.range ?? "");
  const head = { "content-type": TYPES[extname(f.p)] ?? "application/octet-stream", "accept-ranges": "bytes" };
  if (!hit || !range) {
    r.writeHead(hit ? 200 : 404, { ...head, "content-length": f.size });
    return createReadStream(f.p).pipe(r);
  }
  const [start, end] = [Number(range[1]), range[2] ? Number(range[2]) : f.size - 1];
  r.writeHead(206, { ...head, "content-range": `bytes ${start}-${end}/${f.size}`, "content-length": end - start + 1 });
  createReadStream(f.p, { start, end }).pipe(r);
}).listen(4180, "127.0.0.1", () => console.log("http://localhost:4180/benteveo/"));
