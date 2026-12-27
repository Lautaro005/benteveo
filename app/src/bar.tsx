import { ArrowUpIcon } from "@phosphor-icons/react/dist/csr/ArrowUp";
import { CloudArrowUpIcon } from "@phosphor-icons/react/dist/csr/CloudArrowUp";
import { EyeIcon } from "@phosphor-icons/react/dist/csr/Eye";
import { EyeSlashIcon } from "@phosphor-icons/react/dist/csr/EyeSlash";
import { MicrophoneIcon } from "@phosphor-icons/react/dist/csr/Microphone";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke, num, t, useEvent, useStatus, type AgentEvent, type Boot, type Status, type VoiceView } from "./lib";
import { start } from "./ui";
import "./bar.css";

type Ask = Extract<AgentEvent, { kind: "confirm" }>;
type Context = Extract<AgentEvent, { kind: "context" }>;

const QUIET: VoiceView = { on: false, hearing: false, thinking: false, speaking: false, heard: null, note: null, problem: null };

const now = () => performance.timeOrigin + performance.now();

function Bar({ boot }: { boot: Boot }) {
  const [status, setStatus] = useStatus(boot.status);
  const [text, setText] = useState("");
  const [guide, setGuide] = useState(false);
  const [doing, setDoing] = useState<string | null>(null);
  const [say, setSay] = useState("");
  const [held, setHeld] = useState(false);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [context, setContext] = useState<Context | null>(null);
  const [facts, setFacts] = useState<string[]>([]);
  const [peek, setPeek] = useState(false);
  const [voice, setVoice] = useState(QUIET);
  const input = useRef<HTMLInputElement>(null);
  const deny = useRef<HTMLButtonElement>(null);
  const busy = doing !== null;

  useEvent<Status>("open", (s) => {
    setStatus(s);
    input.current?.focus();
    input.current?.select();
    requestAnimationFrame(() => requestAnimationFrame(() => invoke("painted")));
  });
  useEvent<boolean>("closed", (draft) => {
    if (!draft) setText("");
    setSay("");
    setContext(null);
  });
  useEvent<string>("draft", (x) => {
    setGuide(false);
    setText(x);
    input.current?.focus();
  });
  useEvent<AgentEvent>("agent", (e) => {
    switch (e.kind) {
      case "ack":
        setSay("");
        setHeld(false);
        setContext(null);
        setFacts([]);
        setDoing(e.label);
        break;
      case "cursor":
        setAsk(null);
        setDoing(e.label);
        break;
      case "mark":
        setDoing(e.label);
        break;
      case "say":
        setSay(e.text);
        break;
      case "context":
        setContext(e);
        break;
      case "recall":
        setFacts(e.facts);
        break;
      case "confirm":
        setAsk(e);
        break;
      case "released":
        setHeld(true);
        break;
      case "resumed":
        setHeld(false);
        break;
      case "end":
        setDoing(null);
        setAsk(null);
        setHeld(false);
        setSay(e.text);
    }
  });

  useEvent<VoiceView>("voice", setVoice);

  // Quien no está escribiendo queda parado en «No»: un Enter de más no autoriza nada.
  useEffect(() => {
    if (ask && !input.current?.value) deny.current?.focus();
  }, [ask]);

  const submit = () => {
    if (!text.trim()) return input.current?.focus();
    void invoke("ask", { text, guide, sent: now() });
    if (!busy) setContext(null);
    setText("");
    setHeld(false);
  };

  const listen = (on: boolean, as = guide) => void invoke("voice_listen", { on, guide: as });
  const turn = () => {
    setGuide(!guide);
    if (voice.on) listen(true, !guide);
  };

  const need = !busy && (!status.ax ? "ax" : status.searched && !status.model ? "model" : voice.problem);
  // Una respuesta que no entra se recorre también con el teclado.
  const long = !ask && (say.length > 500 || say.split("\n").length > 10);
  const spent = context && (busy || say) ? context : null;
  const heard = voice.heard && <Heard {...voice} />;
  // Que salió una versión se avisa una sola vez, y nunca encima de otra cosa.
  const news = !busy && !say && !need && !voice.on && !heard && status.news;
  const talking = Boolean(ask || say || need || heard || news || (spent && peek));
  // Qué recibe un modelo de afuera: antes de mandar, en general; en un pedido, los datos exactos.
  const sends = !status.outside ? status.looks && t("sends_look", { x: status.looks }) : (facts.length ? t("sends_facts", { x: status.outside, l: facts.join(", ") }) : t(status.shares ? "sends_memory" : "sends_to", { x: status.outside }));
  const holding = busy || held || voice.on || voice.speaking;
  const frame = useFrame(holding ? 42 : 5);

  return (
    <div className="bar" ref={frame} onKeyDown={(e) => e.key === "," && e.metaKey && invoke("show", { what: "settings", section: "" })}>
      <main className="stack">
        {talking && (
          <section className="brow scroll" tabIndex={long ? 0 : undefined}>
            {spent && peek && <Spent {...spent} facts={facts} />}
            {heard}
            {ask ? (
              <div className="ask" role="alertdialog" aria-labelledby="ask" aria-describedby="what">
                <h1 id="ask">{ask.title}</h1>
                <p id="what">{ask.detail}</p>
                <div className="answers">
                  <button ref={deny} className="b" onClick={() => invoke("answer", { id: ask.id, yes: false })}>
                    {t("deny")}
                  </button>
                  <button className="b give" onClick={() => invoke("answer", { id: ask.id, yes: true })}>
                    {t("allow")}
                  </button>
                </div>
              </div>
            ) : (
              <>
                {say && (
                  <p className="say" role="status">
                    {say}
                  </p>
                )}
                {need && (
                  <div className="need">
                    <div>
                      <h1>{t(`need_${need}`)}</h1>
                      <p>{t(`need_${need}_why`)}</p>
                    </div>
                    <Fix need={need} />
                  </div>
                )}
                {news && (
                  <div className="need">
                    <h1>{t("updates_new", { x: news })}</h1>
                    <div className="answers">
                      <button className="b" onClick={() => invoke("update_seen")}>
                        {t("later")}
                      </button>
                      <button className="b" onClick={() => invoke("show", { what: "settings", section: "about" })}>
                        {t("updates_see")}
                      </button>
                    </div>
                  </div>
                )}
              </>
            )}
          </section>
        )}
        <div className="mask">
          <span className={status.screen ? "eye" : "eye shut"} role="img" aria-label={t(status.screen ? "eye_on" : "eye_off")} title={t(status.screen ? "eye_on" : "eye_off")}>
            {status.screen ? <EyeIcon size={20} weight="bold" /> : <EyeSlashIcon size={20} weight="bold" />}
          </span>
          {sends && (
            <span className="eye shut" role="img" aria-label={sends} title={sends}>
              <CloudArrowUpIcon size={20} weight="bold" />
            </span>
          )}
          <input
            ref={input}
            value={text}
            spellCheck={false}
            autoComplete="off"
            aria-label={t(busy ? "add" : guide ? "ask_guide" : "ask")}
            placeholder={t(busy ? "add" : guide ? "ask_guide" : "ask")}
            onChange={(e) => {
              setText(e.target.value);
              // Quien escribe ya no está escuchando.
              if (voice.speaking) void invoke("voice_hush");
            }}
            onMouseDown={() => busy && !held && invoke("hold")}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.nativeEvent.isComposing) submit();
              if (e.key === "Escape" && !busy) void invoke("close");
            }}
          />
          {spent && <Ring {...spent} show={setPeek} />}
          <button className="b mic" aria-pressed={voice.on} aria-label={t("mic")} title={t(voice.on ? "mic_off" : "mic_on")} onClick={() => listen(!voice.on)}>
            <MicrophoneIcon size={20} weight={voice.on ? "fill" : "bold"} />
          </button>
          {!busy && (
            <>
              <button className="b toggle" aria-pressed={guide} onClick={turn}>
                {t("guide")}
              </button>
              <button className="b give go" aria-label={t("send")} title={t("send")} onClick={submit}>
                <ArrowUpIcon size={18} weight="bold" />
              </button>
            </>
          )}
        </div>
        <div className={held ? "foot mask free" : "foot chest"}>
          {busy || held ? (
            <>
              <span role="status">{held ? t("in_control") : ask ? t("waiting_ok") : doing}</span>
              {held && (
                <button className="b give small" onClick={() => invoke("resume")}>
                  {t("resume")}
                </button>
              )}
              {voice.on && !held && <Level />}
              <button className="b small" onClick={() => invoke("stop")}>
                {t("stop")}
              </button>
            </>
          ) : (
            holding && (
              <>
                <span role="status">{t(voice.speaking ? "reading" : voice.thinking ? "understanding" : "listening")}</span>
                {voice.on && <Level />}
                <button className="b small" onClick={() => (voice.speaking ? invoke("voice_hush") : listen(false))}>
                  {t(voice.speaking ? "hush" : "mic_off")}
                </button>
              </>
            )
          )}
        </div>
      </main>
    </div>
  );
}

/** Lo que entendió, para que se note enseguida si escuchó mal. */
function Heard({ heard, note }: VoiceView) {
  return (
    <div className="heard">
      <p>{t("heard", { x: heard! })}</p>
      {note && <p role="status">{note}</p>}
    </div>
  );
}

/** El paso siguiente cuando falta algo para poder ayudar. */
function Fix({ need }: { need: string }) {
  if (need === "ax" || need === "mic")
    return (
      <button className="b give" onClick={() => invoke("permission", { which: need })}>
        {t("open_settings")}
      </button>
    );
  if (need === "device") return null;
  return (
    <button className="b" onClick={() => invoke("show", { what: "settings", section: need === "ear" ? "voice" : "models" })}>
      {t(need === "ear" ? "need_ear_go" : "need_model_go")}
    </button>
  );
}

/** Cuánto se oye. Cambia muchas veces por segundo, así que no pasa por React. */
function Level() {
  const bars = useRef<HTMLSpanElement>(null);
  useEvent<number>("level", (x) => bars.current?.style.setProperty("--l", String(x)));
  return (
    <span className="level" ref={bars} aria-hidden="true">
      <i />
      <i />
      <i />
      <i />
    </span>
  );
}

const share = ({ used, total, known }: Context) => t(known ? "context_used" : "context_about", { used: num(used), total: num(total) });

/** Cuánto del contexto se usó. En qué se fue aparece al pasar el mouse o llegar con el teclado. */
function Ring({ show, ...c }: Context & { show: (on: boolean) => void }) {
  const { used, total } = c;
  const part = Math.min(1, used / Math.max(1, total));
  // La barra crece debajo del mouse: un instante afuera no alcanza para cerrarlo.
  const leaving = useRef(0);
  const on = (x: boolean) => {
    clearTimeout(leaving.current);
    if (x) show(true);
    else leaving.current = setTimeout(show, 160, false);
  };
  useEffect(
    () => () => {
      clearTimeout(leaving.current);
      show(false);
    },
    [],
  );
  return (
    <span
      className="ring"
      role="meter"
      tabIndex={0}
      aria-label={t("context")}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={Math.min(used, total)}
      aria-valuetext={share(c)}
      onMouseEnter={() => on(true)}
      onMouseLeave={() => on(false)}
      onFocus={() => on(true)}
      onBlur={() => on(false)}
    >
      <svg width="20" height="20" viewBox="0 0 20 20" fill="none" strokeWidth="3.5">
        <circle cx="10" cy="10" r="7.5" stroke="var(--mask3)" />
        <circle cx="10" cy="10" r="7.5" stroke="var(--on)" strokeDasharray={`${Math.max(1.2, part * 47.12)} 48`} transform="rotate(-90 10 10)" />
      </svg>
    </span>
  );
}

/** En qué se fue el contexto de la última respuesta. */
function Spent({ facts, ...c }: Context & { facts: string[] }) {
  const { rules, screen, memory, task, reply } = c.parts;
  const rows = { rules, screen, memory, task, reply, free: Math.max(0, c.total - c.used) };
  return (
    <div className="spent">
      <h1>
        {t("context")}: {share(c)}
      </h1>
      <dl>
        {Object.entries(rows).map(([k, n]) => (
          <div key={k}>
            <dt>{t(`ctx_${k}`)}</dt>
            <dd>{num(n)}</dd>
          </div>
        ))}
      </dl>
      {facts.length > 0 && (
        <p>
          {t("ctx_memory")}: {facts.join(", ")}
        </p>
      )}
      {c.folded > 0 && <p>{t("ctx_folded", { n: c.folded })}</p>}
    </div>
  );
}

/** La ventana mide lo mismo que su contenido: la ceja crece hacia arriba y el pecho hacia abajo.
 *  Hasta que la ventana cambia de verdad, el contenido se corre lo justo para que el antifaz no salte. */
function useFrame(below: number) {
  const root = useRef<HTMLDivElement>(null);
  const shown = useRef(below);
  const want = useRef({ h: 0, below });
  useLayoutEffect(() => {
    const stack = root.current!.firstElementChild as HTMLElement;
    const settle = () => {
      shown.current = want.current.below;
      stack.style.bottom = "0px";
    };
    const send = () => {
      const h = Math.round(stack.getBoundingClientRect().height);
      if (h === want.current.h && below === want.current.below) return;
      want.current = { h, below };
      stack.style.bottom = `${shown.current - below}px`;
      void invoke("size", { above: h - below, below });
    };
    const resized = () => Math.abs(innerHeight - want.current.h) < 1 && settle();
    send();
    const late = setTimeout(settle, 120);
    const o = new ResizeObserver(send);
    o.observe(stack);
    addEventListener("resize", resized);
    return () => {
      clearTimeout(late);
      o.disconnect();
      removeEventListener("resize", resized);
    };
  }, [below]);
  return root;
}

start(Bar);
