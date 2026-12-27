import { useEffect, useRef, useState, type ReactNode } from "react";
import { invoke, t, useEvent, useStatus, type Boot, type Settings, type Status } from "./lib";
import { Memory } from "./memory";
import { Models } from "./models";
import { Privacy } from "./privacy";
import { Give, Pick, Recorder, start, Switch } from "./ui";
import { Updates } from "./update";
import { Voice } from "./voice";
import "./settings.css";

const SECTIONS = ["general", "models", "voice", "behavior", "memory", "permissions", "privacy", "about"] as const;
type Section = (typeof SECTIONS)[number];
const section = (x: string): Section => SECTIONS.find((s) => s === x) ?? "general";

export type Shared = { s: Settings; status: Status; put: (s: Settings) => void; set: (change: Partial<Omit<Settings, "model" | "eyes">>) => void };

function App({ boot }: { boot: Boot }) {
  const [now, setNow] = useState(() => section(location.hash.slice(1)));
  const [s, put] = useState(boot.settings);
  const [status, setStatus] = useStatus(boot.status);
  const [failed, setFailed] = useState("");
  const main = useRef<HTMLElement>(null);
  const go = (x: Section) => {
    setNow(x);
    setFailed("");
    history.replaceState(null, "", `#${x}`);
    main.current?.scrollTo(0, 0);
  };
  useEvent<string>("section", (x) => go(section(x)));

  // Al volver de Ajustes o de otra app, el estado puede haber cambiado.
  useEffect(() => {
    const read = () => void invoke<Status>("status").then(setStatus);
    addEventListener("focus", read);
    return () => removeEventListener("focus", read);
  }, []);

  const shared: Shared = {
    s,
    status,
    put,
    set: (change) => {
      const before = s;
      // Se ve al instante; si no se pudo guardar, vuelve atrás y lo dice.
      put({ ...s, ...change });
      setFailed("");
      invoke<Settings>("set", { change }).then(put, (e) => {
        put(before);
        setFailed(String(e));
      });
    },
  };

  return (
    <div className="set">
      <nav className="mask" aria-label={t("settings")} data-tauri-drag-region>
        {SECTIONS.map((x) => (
          <button key={x} aria-current={x === now ? "page" : undefined} onClick={() => go(x)}>
            {t(`sec_${x}`)}
          </button>
        ))}
      </nav>
      <main ref={main} className="brow scroll" tabIndex={-1}>
        <div className="drag" data-tauri-drag-region />
        <h1>{t(`sec_${now}`)}</h1>
        {failed && (
          <p className="error" role="alert">
            {t(failed)}
          </p>
        )}
        {now === "general" && <General {...shared} langs={boot.langs} />}
        {now === "models" && <Models {...shared} />}
        {now === "voice" && <Voice {...shared} />}
        {now === "behavior" && <Behavior {...shared} />}
        {now === "memory" && <Memory {...shared} />}
        {now === "permissions" && <Permissions {...shared} />}
        {now === "privacy" && <Privacy {...shared} />}
        {now === "about" && <About {...shared} version={boot.version} />}
      </main>
    </div>
  );
}

/** Una opción: qué es a la izquierda, el control a la derecha. */
export function Line({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="line">
      <div>
        <strong>{title}</strong>
        {hint && <small>{hint}</small>}
      </div>
      {children}
    </div>
  );
}

function General({ s, set, put, langs }: Shared & { langs: [string, string][] }) {
  return (
    <section>
      <Line title={t("lang")} hint={t("lang_hint")}>
        <select className="f" aria-label={t("lang")} value={s.lang ?? ""} onChange={(e) => set({ lang: e.target.value })}>
          <option value="">{t("lang_system")}</option>
          {langs.map(([k, name]) => (
            <option key={k} value={k}>
              {name}
            </option>
          ))}
        </select>
      </Line>
      <Line title={t("theme")}>
        <Pick
          label={t("theme")}
          value={s.theme}
          options={[
            ["system", t("theme_system")],
            ["light", t("theme_light")],
            ["dark", t("theme_dark")],
          ]}
          onChange={(theme) => set({ theme })}
        />
      </Line>
      <Line title={t("shortcut")} hint={t("shortcut_hint")}>
        <Recorder shortcut={s.shortcut} onChange={put} />
      </Line>
      <Line title={t("login")}>
        <Switch on={s.login} label={t("login")} onChange={(login) => set({ login })} />
      </Line>
      <Line title={t("welcome_again")}>
        <button className="b" onClick={() => invoke("show", { what: "welcome", section: "" })}>
          {t("welcome_again_go")}
        </button>
      </Line>
    </section>
  );
}

function Behavior({ s, set }: Shared) {
  return (
    <>
      <section>
        <Line title={t("pace")} hint={t("pace_hint")}>
          <Pick
            label={t("pace")}
            value={s.pace}
            options={[
              ["calm", t("pace_calm")],
              ["normal", t("pace_normal")],
              ["fast", t("pace_fast")],
            ]}
            onChange={(pace) => set({ pace })}
          />
        </Line>
      </section>
      <section>
        <h2>{t("asks_first")}</h2>
        {(["edit", "link"] as const).map((k) => (
          <Line key={k} title={t(`asks_${k}`)}>
            <Switch on={s.confirm[k]} label={t(`asks_${k}`)} onChange={(on) => set({ confirm: { ...s.confirm, [k]: on } })} />
          </Line>
        ))}
        <p className="soft">{t("asks_always")}</p>
      </section>
      <section>
        <h2>{t("cursor")}</h2>
        <Line title={t("cursor_size")}>
          <Pick
            label={t("cursor_size")}
            value={s.cursor.big ? "big" : "normal"}
            options={[
              ["normal", t("size_normal")],
              ["big", t("size_big")],
            ]}
            onChange={(x) => set({ cursor: { ...s.cursor, big: x === "big" } })}
          />
        </Line>
        <Line title={t("cursor_label")}>
          <Switch on={s.cursor.label} label={t("cursor_label")} onChange={(label) => set({ cursor: { ...s.cursor, label } })} />
        </Line>
      </section>
    </>
  );
}

function Permissions({ status }: Shared) {
  const [asked, setAsked] = useState(false);
  const one = (which: "ax" | "screen" | "mic", on: boolean) => (
    <Line title={t(`perm_${which}`)} hint={t(`p_${which}`)}>
      <Give which={which} on={on} first={which === "mic" && status.mic === "new"} onAsk={() => setAsked(which === "screen")} />
    </Line>
  );
  return (
    <section>
      {one("ax", status.ax)}
      {one("screen", status.screen)}
      {asked && !status.screen && (
        <div className="note" role="status">
          <p>{t("relaunch_hint")}</p>
          <button className="b" onClick={() => invoke("relaunch")}>
            {t("relaunch")}
          </button>
        </div>
      )}
      {one("mic", status.mic === "yes")}
    </section>
  );
}

function About({ version, ...shared }: Shared & { version: string }) {
  const site = (which: string, key: string) => (
    <button className="link" onClick={() => invoke("open_site", { which })}>
      {t(key)}
    </button>
  );
  return (
    <>
      <section>
        <h2>Benteveo</h2>
        <p>{t("about_text")}</p>
        <p className="soft">{t("about_version", { x: version })}</p>
        <div className="links">
          {site("site", "about_site")}
          {site("code", "about_code")}
          {site("report", "about_report")}
        </div>
      </section>
      <Updates {...shared} version={version} />
      <section>
        <p>{t("about_open")}</p>
        {site("license", "about_license")}
        <p className="soft">{t("about_credits")}</p>
      </section>
    </>
  );
}

start(App);
