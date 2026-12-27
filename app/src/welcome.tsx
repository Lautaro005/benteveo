import { CheckIcon } from "@phosphor-icons/react/dist/csr/Check";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { invoke, keys, num, t, useEvent, useStatus, type Advice, type AgentEvent, type Boot, type Model, type Settings, type Status } from "./lib";
import { Pick, Recorder, start } from "./ui";
import "./welcome.css";

const STEPS = 6;

function Welcome({ boot }: { boot: Boot }) {
  const [s, setS] = useState(boot.settings);
  const [step, setStep] = useState(Math.min(boot.settings.welcome.step, STEPS - 1));
  const [status, setStatus] = useStatus(boot.status);
  const title = useRef<HTMLHeadingElement>(null);

  // Se guarda en cada paso: si se cierra o hay que reiniciar, sigue donde estaba.
  const go = (n: number) => {
    setStep(n);
    void invoke<Settings>("set", { change: { welcome: { step: n, done: s.welcome.done } } }).then(setS);
  };
  const first = useRef(true);
  useEffect(() => {
    if (!first.current) title.current?.focus();
    first.current = false;
  }, [step]);
  const next = () => go(step + 1);

  const say = (head: string, text: string, more?: ReactNode) => (
    <div className="say" key={head}>
      <h1 ref={title} tabIndex={-1}>
        {head}
      </h1>
      <p>{text}</p>
      {more}
    </div>
  );

  let view: [ReactNode, ReactNode];
  if (step === 0) view = [say(t("w1_title"), t("w1_text")), <Lang boot={boot} next={next} />];
  else if (step === 1) view = [say(t("w2_title"), t("w2_text")), <Demo next={next} />];
  else if (step === 2) view = Permissions({ status, setStatus, next, say });
  else if (step === 3)
    view = [
      say(
        t("w4_title"),
        t("w4_text"),
        <dl className="where">
          <dt>{t("w4_here")}</dt>
          <dd>{t("w4_here_text")}</dd>
          <dt>{t("w4_out")}</dt>
          <dd>{t("w4_out_text")}</dd>
        </dl>,
      ),
      <Choose next={next} status={status} />,
    ];
  else if (step === 4)
    view = [
      say(t("w5_title"), t("w5_text")),
      <div className="act">
        <Recorder shortcut={s.shortcut} onChange={setS} />
        <button className="b" onClick={next}>
          {t("next")}
        </button>
      </div>,
    ];
  else view = [null, null];

  return (
    <div className="walk">
      <div className="drag" data-tauri-drag-region />
      <main>
        {step === 5 ? (
          <First shortcut={s.shortcut} say={say} />
        ) : (
          <>
            <div className="brow top">{view[0]}</div>
            <div className="mask do">{view[1]}</div>
          </>
        )}
      </main>
      <nav className="brow" aria-label={t("welcome_again")}>
        <ol>
          {Array.from({ length: STEPS }, (_, i) => (
            <li key={i}>
              <button aria-current={i === step ? "step" : undefined} disabled={i > step} onClick={() => i !== step && go(i)}>
                {i < step && <CheckIcon size={14} weight="bold" />}
                {t(`w_${i + 1}`)}
              </button>
            </li>
          ))}
        </ol>
      </nav>
    </div>
  );
}

type Say = (head: string, text: string) => ReactNode;

function Lang({ boot, next }: { boot: Boot; next: () => void }) {
  return (
    <div className="act">
      <Pick label={t("lang")} value={boot.lang} options={boot.langs} onChange={(lang) => invoke("set", { change: { lang } })} />
      <button className="b" onClick={next}>
        {t("next")}
      </button>
    </div>
  );
}

/** El cursor de verdad recorre tres lugares de esta ventana. No toca nada. */
function Demo({ next }: { next: () => void }) {
  const list = useRef<HTMLUListElement>(null);
  const [at, setAt] = useState(-1);
  const [state, setState] = useState<"new" | "running" | "seen">("new");
  useEvent<number>("demo", setAt);
  const run = () => {
    setAt(-1);
    setState("running");
    const stops = [...list.current!.children].map((e, i) => {
      const r = e.getBoundingClientRect();
      return { x: r.x, y: r.y, w: r.width, h: r.height, label: t(`demo_do_${i + 1}`) };
    });
    void invoke("demo", { stops }).finally(() => setState("seen"));
  };
  return (
    <div className="act">
      <ul ref={list} className="stops">
        {[1, 2, 3].map((n, i) => (
          <li key={n} data-on={i <= at || undefined}>
            {t(`demo_${n}`)}
          </li>
        ))}
      </ul>
      {state === "new" ? (
        <button className="b give" onClick={run}>
          {t("w2_go")}
        </button>
      ) : (
        <>
          <button className="link" disabled={state === "running"} onClick={run}>
            {t("w2_again")}
          </button>
          <button className="b" onClick={next}>
            {t("next")}
          </button>
        </>
      )}
    </div>
  );
}

/** De a uno. Mientras se ve el paso se fija si ya lo dieron, y sigue solo. */
function Permissions({ status, setStatus, next, say }: { status: Status; setStatus: (s: Status) => void; next: () => void; say: Say }): [ReactNode, ReactNode] {
  if (status.ax && status.screen && status.mic === "yes")
    return [
      say(t("w3_done"), t("w3_done_text")),
      <div className="act">
        <button className="b" onClick={next}>
          {t("next")}
        </button>
      </div>,
    ];
  // El micrófono va al final y es opcional: sin él anda todo menos hablar.
  const which = !status.ax ? "ax" : !status.screen ? "screen" : "mic";
  const w = { ax: "w3a", screen: "w3s", mic: "w3m" }[which];
  return [say(t(`${w}_title`), t(`${w}_text`)), <Give key={which} which={which} first={status.mic === "new"} how={t(`${w}_how`)} setStatus={setStatus} next={next} />];
}

function Give({ which, first, how, setStatus, next }: { which: "ax" | "screen" | "mic"; first: boolean; how: string; setStatus: (s: Status) => void; next: () => void }) {
  const [asked, setAsked] = useState(false);
  useEffect(() => {
    const i = setInterval(() => void invoke<Status>("status").then(setStatus), 1000);
    return () => clearInterval(i);
  }, []);
  const give = () => {
    setAsked(true);
    void invoke("permission", { which });
  };
  return (
    <div className="act">
      <div className="t">
        <strong>{t(`perm_${which}`)}</strong>
        <small>{how}</small>
      </div>
      <button className="link" onClick={next}>
        {t(which === "mic" ? "w3m_skip" : "later")}
      </button>
      {which === "screen" && asked ? (
        <>
          <button className="link" onClick={give}>
            {t("open_settings")}
          </button>
          <button className="b" onClick={() => invoke("relaunch")}>
            {t("relaunch")}
          </button>
        </>
      ) : (
        <button className="b give" onClick={give}>
          {t(which === "mic" && first ? "p_allow" : "open_settings")}
        </button>
      )}
    </div>
  );
}

function Choose({ next, status }: { next: () => void; status: Status }) {
  const [a, setA] = useState<Advice | null>(null);
  const [tried, setTried] = useState<Model | null>(null);
  const [trying, setTrying] = useState(false);
  const [bad, setBad] = useState("");
  const look = () => void invoke<Advice>("advice").then(setA);
  useEffect(() => {
    look();
    addEventListener("focus", look);
    return () => removeEventListener("focus", look);
  }, []);
  const others = (
    <button className="link" onClick={() => invoke("show", { what: "settings", section: "models" })}>
      {t("w4_others")}
    </button>
  );
  // Uno de afuera se elige en Configuración: al volver, acá se ve cuál es y a dónde va lo que ve.
  if (status.outside)
    return (
      <div className="act">
        <div className="t">
          <strong>{status.model}</strong>
          <small role="status">{t("w4_chosen", { x: status.outside })}</small>
        </div>
        {others}
        <button className="b" onClick={next}>
          {t("next")}
        </button>
      </div>
    );
  if (!a) return <p role="status">{t("w4_looking")}</p>;
  if (!a.slot || !a.name)
    return (
      <div className="act">
        <div className="t">
          <strong>{t("w4_none")}</strong>
          <small>{a.download ? t("w4_get", { x: a.download }) : t("w4_get_none", { g: a.gigas })}</small>
        </div>
        {others}
        <button className="b" onClick={next}>
          {t("later")}
        </button>
        {a.download && (
          <button className="b" onClick={() => invoke("open_site", { which: "llama" })}>
            {t("w4_llama")}
          </button>
        )}
      </div>
    );
  const right = tried?.trial?.right ?? 0;
  const text = bad ? bad : tried?.trial ? (right >= 2 ? t("w4_ok", { s: num(tried.trial.first_ms / 1000, 1) }) : t("w4_weak", { n: right })) : t(a.measured ? "advice_best" : "advice_other", { g: a.gigas, x: a.name });
  return (
    <div className="act">
      <div className="t">
        <strong>{a.name}</strong>
        <small role={bad ? "alert" : "status"}>{text}</small>
      </div>
      {others}
      {tried ? (
        <button className="b" onClick={next}>
          {t("next")}
        </button>
      ) : (
        <button
          className="b"
          disabled={trying}
          onClick={() => {
            setTrying(true);
            setBad("");
            invoke<Model>("model_try", { slot: a.slot })
              .then(setTried, (e) => setBad(t(String(e))))
              .finally(() => setTrying(false));
          }}
        >
          {t(trying ? "trying" : "try")}
        </button>
      )}
    </div>
  );
}

/** Una tarea de verdad, que manda el usuario. */
function First({ shortcut, say }: { shortcut: string; say: Say }) {
  const [state, setState] = useState<"new" | "running" | "done">("new");
  const [bad, setBad] = useState("");
  useEvent<AgentEvent>("agent", (e) => {
    if (e.kind === "ack") setState("running");
    if (e.kind === "end") {
      setState(e.ok ? "done" : "new");
      setBad(e.ok ? "" : t("w6_failed", { x: e.text }));
    }
  });
  const end = () => void invoke("set", { change: { welcome: { step: 0, done: true } } }).then(() => getCurrentWindow().close());
  return (
    <>
      <div className="brow top">{state === "done" ? say(t("w6_done"), t("w6_done_text", { k: keys(shortcut).join(" ") })) : say(t("w6_title"), t("w6_text"))}</div>
      <div className="mask do">
        <div className="act">
          <div className="t">
            <strong>{t("w6_task")}</strong>
            {state === "running" && <small role="status">{t("w6_running")}</small>}
            {bad && <small role="alert">{bad}</small>}
          </div>
          {state !== "done" && (
            <button className="link" onClick={end}>
              {t("later")}
            </button>
          )}
          {state === "done" ? (
            <button className="b" onClick={end}>
              {t("w6_end")}
            </button>
          ) : (
            <button className="b give" disabled={state === "running"} onClick={() => invoke("draft", { text: t("w6_task") })}>
              {t("w6_go")}
            </button>
          )}
        </div>
      </div>
    </>
  );
}

start(Welcome);
