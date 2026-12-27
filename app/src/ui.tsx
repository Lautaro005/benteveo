import { CrosshairIcon } from "@phosphor-icons/react/dist/csr/Crosshair";
import { EarIcon } from "@phosphor-icons/react/dist/csr/Ear";
import { ImageIcon } from "@phosphor-icons/react/dist/csr/Image";
import { SpeakerHighIcon } from "@phosphor-icons/react/dist/csr/SpeakerHigh";
import { WrenchIcon } from "@phosphor-icons/react/dist/csr/Wrench";
import { useEffect, useId, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { boot, invoke, keys, pressed, t, useEvent, type Boot, type Settings, type Skills, type Status } from "./lib";
import "./tokens.css";

/** Arranca una ventana. Si cambia el idioma, se dibuja de nuevo entera. */
export function start(View: (p: { boot: Boot }) => ReactNode) {
  function Root({ first }: { first: Boot }) {
    const [b, set] = useState(first);
    useEvent("settings", () => void boot().then((n) => n.lang !== b.lang && set(n)));
    return <View key={b.lang} boot={b} />;
  }
  boot().then((b) => createRoot(document.getElementById("root")!).render(<Root first={b} />));
}

/** Un permiso de macOS: dado, o el botón para darlo. La primera vez alcanza con el cartel del sistema. */
export function Give({ which, on, first, onAsk }: { which: "ax" | "screen" | "mic"; on: boolean; first?: boolean; onAsk?: () => void }) {
  if (on) return <span className="state">{t("p_on")}</span>;
  return (
    <button
      className="b give"
      onClick={() => {
        onAsk?.();
        void invoke("permission", { which });
      }}
    >
      {t(first ? "p_allow" : "open_settings")}
    </button>
  );
}

export function Switch({ on, label, onChange }: { on: boolean; label: string; onChange: (on: boolean) => void }) {
  return <button type="button" role="switch" className="sw" aria-checked={on} aria-label={label} onClick={() => onChange(!on)} />;
}

export function Pick<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: [T, string][]; onChange: (v: T) => void }) {
  const name = useId();
  return (
    <fieldset className="seg">
      <legend className="sr">{label}</legend>
      {options.map(([v, text]) => (
        <label key={v}>
          <input type="radio" name={name} checked={v === value} onChange={() => onChange(v)} />
          {text}
        </label>
      ))}
    </fieldset>
  );
}

export function Keys({ shortcut }: { shortcut: string }) {
  return (
    <span className="keys">
      {keys(shortcut).map((k) => (
        <kbd key={k}>{k}</kbd>
      ))}
    </span>
  );
}

/** Muestra el atajo y deja elegir otro apretándolo. */
export function Recorder({ shortcut, onChange }: { shortcut: string; onChange: (s: Settings) => void }) {
  const [on, setOn] = useState(false);
  const [bad, setBad] = useState("");
  useEffect(() => {
    if (!on) return;
    void invoke("shortcut_pause", { on: true });
    const down = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape" && !e.metaKey && !e.ctrlKey && !e.altKey) return setOn(false);
      const k = pressed(e);
      if (!k) return;
      invoke<Settings>("set", { change: { shortcut: k } })
        .then((s) => {
          setBad("");
          onChange(s);
          setOn(false);
        })
        .catch((x) => setBad(String(x)));
    };
    addEventListener("keydown", down, true);
    const stop = () => setOn(false);
    addEventListener("blur", stop);
    return () => {
      removeEventListener("keydown", down, true);
      removeEventListener("blur", stop);
      void invoke("shortcut_pause", { on: false });
    };
  }, [on]);
  return (
    <div className="rec">
      {on ? <span aria-live="polite">{t("shortcut_press")}</span> : <Keys shortcut={shortcut} />}
      <button
        type="button"
        className="b"
        onClick={() => {
          setBad("");
          setOn(!on);
        }}
      >
        {t(on ? "cancel" : "change")}
      </button>
      {bad && (
        <p className="error" role="alert">
          {t(bad)}
        </p>
      )}
    </div>
  );
}

const SKILLS = [
  ["sees", ImageIcon],
  ["points", CrosshairIcon],
  ["hears", EarIcon],
  ["speaks", SpeakerHighIcon],
  ["tools", WrenchIcon],
] as const;
export function Caps({ skills }: { skills: Skills }) {
  const has = SKILLS.filter(([k]) => skills[k]);
  if (!has.length) return null;
  return (
    <span className="caps">
      {has.map(([k, Icon]) => (
        <span key={k} role="img" aria-label={t(`skill_${k}`)} title={t(`skill_${k}`)}>
          <Icon size={18} />
        </span>
      ))}
    </span>
  );
}

/** Qué datos recibe una empresa cuando su modelo no corre en esta compu. */
export function Gets({ x, eyes = false, memory = false }: { x: string; eyes?: boolean; memory?: boolean }) {
  return (
    <div className="gets">
      <p>{t(eyes ? "gets_eyes" : "gets", { x })}</p>
      {!eyes && (
        <ul>
          {["gets_ask", "gets_screen", "gets_picture", memory ? "gets_memory" : "gets_no_memory"].map((k) => (
            <li key={k}>{t(k)}</li>
          ))}
        </ul>
      )}
      <p>{t("gets_never", { x })}</p>
    </div>
  );
}

/** Lo que sale de esta compu con los modelos elegidos ahora, o nada si los dos corren acá. */
export function Leaves({ status, memory }: { status: Status; memory: boolean }) {
  const eyes = status.looks !== status.outside && status.looks;
  if (!status.outside && !eyes) return null;
  return (
    <div className="note leaves">
      {status.outside && (
        <>
          <strong>{t("agree_title", { m: status.model ?? "", x: status.outside })}</strong>
          <Gets x={status.outside} memory={memory} />
        </>
      )}
      {eyes && <Gets x={eyes} eyes />}
    </div>
  );
}
