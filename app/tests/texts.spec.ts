import { expect, test } from "@playwright/test";
import { readdirSync, readFileSync } from "node:fs";
import { LANGS, texts } from "./fake";

const src = new URL("../src/", import.meta.url);
const code = readdirSync(src).filter((f) => f.endsWith(".tsx") || f.endsWith(".ts")).map((f) => [f, readFileSync(new URL(f, src), "utf8")] as const);

test("cada texto que se usa está en los seis idiomas", () => {
  const en = texts("en");
  const used = code.flatMap(([f, s]) => [...s.matchAll(/\bt\(\s*"([a-z0-9_]+)"/g)].map((m) => [f, m[1]!] as const));
  expect(used.length).toBeGreaterThan(80);
  expect(used.filter(([, k]) => !(k in en))).toEqual([]);
  // Los mismos textos y los mismos huecos en todos.
  const holes = (x: string) => [...x.matchAll(/\{\w+\}/g)].map((m) => m[0]).sort();
  for (const l of LANGS) {
    const x = texts(l);
    expect(Object.keys(x).sort(), l).toEqual(Object.keys(en).sort());
    expect(Object.keys(x).filter((k) => String(holes(x[k]!)) !== String(holes(en[k]!)) || !x[k]!.trim() || x[k]!.includes("\u2014")), l).toEqual([]);
  }
});

test("no hay textos escritos en el código", () => {
  const loose = code.flatMap(([f, s]) => [...s.matchAll(/>\s*([A-Za-zÁ-ú¿¡][^<>{}=;()]*[a-zá-ú])\s*</g)].map((m) => `${f}: ${m[1]}`)).filter((x) => !/: (Benteveo|(void )?invoke)$/.test(x));
  expect(loose).toEqual([]);
});
