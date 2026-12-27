import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";

export { invoke };

export type Mic = "new" | "no" | "yes";
export type Status = { ax: boolean; screen: boolean; mic: Mic; model: string | null; slot: string | null; outside: string | null; looks: string | null; shares: boolean; searched: boolean; busy: boolean; news: string | null };
export type Skills = { sees: boolean; points: boolean; hears: boolean; speaks: boolean; tools: boolean };
export type Trial = { skills: Skills; right: number; first_ms: number; total_ms: number };
export type Model = { slot: string; id: string; name: string; skills: Skills; trial: Trial | null; context: number | null; loaded: boolean; on: boolean; away: boolean };
export type Row = { base: string; kind: string; name: string; to: string; local: boolean; needs_key: boolean; has_key: boolean; own: boolean; agreed: boolean; agreed_eyes: boolean };
export type Provider = Row & { state: string; detail: string; models: Model[] };
export type Settings = {
  lang: string | null;
  theme: "system" | "light" | "dark";
  shortcut: string;
  login: boolean;
  pace: "calm" | "normal" | "fast";
  confirm: { edit: boolean; link: boolean };
  cursor: { big: boolean; label: boolean };
  memory: { learn: boolean; outside: boolean };
  voice: { ear: string | null; lang: string | null; open: boolean; read: Read | null; voice: string | null; speed: "slow" | "normal" | "fast" };
  welcome: { step: number; done: boolean };
  updates: boolean;
  model: string | null;
  eyes: string | null;
};
export type Read = "never" | "reply" | "always";
export type VoiceView = { on: boolean; hearing: boolean; thinking: boolean; speaking: boolean; heard: string | null; note: string | null; problem: "mic" | "ear" | "device" | null };
export type VoiceInfo = { access: Mic; ears: [string, string][]; ear: string | null; voices: { id: string; name: string; model: string | null; lang: string | null }[]; reads: Read; own: boolean; langs: [string, string][] };
export type Boot = { ui: Record<string, string>; lang: string; langs: [string, string][]; status: Status; settings: Settings; version: string };
export type UpdateView = { stage: "idle" | "looking" | "current" | "none" | "offline" | "new" | "get" | "build" | "ready" | "failed"; version: string; notes: string; done: number; error: string | null; gigas: number | null; updated: boolean };
export type Advice = { gigas: number; slot: string | null; name: string | null; measured: boolean; download: string | null };
export type AgentEvent =
  | { kind: "ack" | "cursor" | "mark"; label: string }
  | { kind: "say" | "released"; text: string }
  | { kind: "confirm"; id: number; title: string; detail: string }
  | { kind: "resumed" }
  | { kind: "context"; used: number; total: number; known: boolean; parts: Record<"rules" | "screen" | "memory" | "task" | "reply", number>; folded: number }
  | { kind: "recall"; facts: string[] }
  | { kind: "end"; ok: boolean; stopped: boolean; text: string };

let ui: Record<string, string> = {};
let lang = "en";

export async function boot(): Promise<Boot> {
  const b = await invoke<Boot>("boot");
  ui = b.ui;
  lang = b.lang;
  document.documentElement.lang = lang;
  return b;
}

/** Un texto de la interfaz. Los errores que manda la app llegan como clave o ya escritos. */
export const t = (k: string, v: Record<string, string | number> = {}) => (ui[k] ?? k).replace(/\{(\w+)\}/g, (m, x: string) => String(v[x] ?? m));
export const num = (n: number, max = 0) => new Intl.NumberFormat(lang, { maximumFractionDigits: max, minimumFractionDigits: n < 10 ? max : 0 }).format(n);
export const when = (ms: number) => new Intl.DateTimeFormat(lang, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }).format(ms);

export const day = (ms: number) => new Intl.DateTimeFormat(lang, { day: "numeric", month: "short", year: "numeric" }).format(ms);

/** Escucha un evento de la app mientras el componente está a la vista. */
export function useEvent<T>(name: string, f: (x: T) => void) {
  const now = useRef(f);
  now.current = f;
  useEffect(() => {
    const on: EventCallback<T> = (e) => now.current(e.payload);
    const off = listen<T>(name, on);
    return () => void off.then((x) => x());
  }, [name]);
}

/** El estado de la app, al día con sus avisos. */
export function useStatus(first: Status) {
  const [s, set] = useState(first);
  useEvent<Status>("status", set);
  return [s, set] as const;
}

const NAMES: Record<string, string> = { cmd: "⌘", super: "⌘", command: "⌘", shift: "⇧", alt: "⌥", option: "⌥", ctrl: "⌃", control: "⌃", enter: "↩", tab: "⇥", backspace: "⌫", arrowup: "↑", arrowdown: "↓", arrowleft: "←", arrowright: "→", comma: ",", period: ".", slash: "/", semicolon: ";", quote: "'", minus: "-", equal: "=", backquote: "`", bracketleft: "[", bracketright: "]", backslash: "\\" };
/** «Cmd+Shift+Space» como lo muestra macOS. */
export const keys = (shortcut: string) =>
  shortcut.split("+").map((k) => {
    const low = k.toLowerCase();
    return low === "space" ? t("key_space") : (NAMES[low] ?? k.replace(/^(Key|Digit)/, "").toUpperCase());
  });

/** El atajo que se apretó, como lo entiende la app. Nada mientras solo hay teclas modificadoras. */
export function pressed(e: { code: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean; shiftKey: boolean }): string | null {
  if (/^(Meta|Control|Alt|Shift|OS|Fn|Caps)/.test(e.code)) return null;
  return [e.metaKey && "Cmd", e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.code].filter(Boolean).join("+");
}
