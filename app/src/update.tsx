import { useEffect, useState } from "react";
import { invoke, t, useEvent, type UpdateView } from "./lib";
import { Line, type Shared } from "./settings";
import { Switch } from "./ui";

/** Las novedades llegan escritas en Markdown simple: viñetas y párrafos. */
export function Notes({ text }: { text: string }) {
  const lines = text.split("\n").map((l) => l.replace(/\*\*|`/g, "").trim());
  const items = lines.filter((l) => /^[-*] /.test(l)).map((l) => l.slice(2));
  const plain = lines.filter((l) => l && !/^[-*#] ?/.test(l));
  return (
    <div className="news">
      {plain.map((l) => (
        <p key={l}>{l}</p>
      ))}
      {items.length > 0 && (
        <ul>
          {items.map((l) => (
            <li key={l}>{l}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

const INSTALL = "curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh";

export function Updates({ s, set: change, version }: Shared & { version: string }) {
  const [u, set] = useState<UpdateView | null>(null);
  const [bad, setBad] = useState("");
  const [copied, setCopied] = useState(false);
  useEvent<UpdateView>("update", (x) => {
    set(x);
    setBad("");
  });
  useEffect(() => {
    void invoke<UpdateView>("update_state").then(set);
    void invoke("update_seen");
  }, []);
  if (!u) return null;
  const x = { x: u.version };
  const working = u.stage === "get" || u.stage === "build";
  const offered = ["new", "get", "build", "ready", "failed"].includes(u.stage);
  const why = bad || (u.error && ({ offline: "updates_offline", space: "updates_space", swap: "updates_swap", tools: "updates_tools" }[u.error] ?? "updates_failed"));
  const calm = { current: "updates_now", none: "updates_none", looking: "updates_looking", offline: "updates_offline" }[u.stage as string] ?? "updates_never";
  return (
    <section aria-labelledby="updates">
      <h2 id="updates">{t("updates")}</h2>
      {offered ? (
        <div className="note form fresh">
          <h3>{t(u.stage === "ready" ? "updates_ready" : "updates_new", x)}</h3>
          {u.notes && u.stage !== "ready" && <Notes text={u.notes} />}
          {u.stage === "ready" && <p>{t("updates_ready_text")}</p>}
          {(u.stage === "new" || u.stage === "failed") && <p className="soft">{t("updates_how")}</p>}
          {why && (
            <p className="error" role="alert">
              {t(why, { n: u.gigas ?? 4 })}
            </p>
          )}
          {u.error === "tools" && (
            <div className="command">
              <code>{INSTALL}</code>
              <button className="b" onClick={() => void invoke("update_copy").then(() => setCopied(true))}>
                {t(copied ? "copied" : "copy")}
              </button>
            </div>
          )}
          {working ? (
            <div className="going">
              <p id="going">{t(u.stage === "get" ? "updates_get" : "updates_build", { ...x, n: u.done })}</p>
              <progress max={100} value={u.stage === "get" ? 0 : u.done} aria-labelledby="going" />
            </div>
          ) : (
            <div className="answers">
              {u.stage === "failed" && u.error !== "offline" && u.error !== "space" && u.error !== "tools" && (
                <button className="link" onClick={() => invoke("update_log")}>
                  {t("updates_log")}
                </button>
              )}
              {u.stage === "ready" ? (
                <button className="b" onClick={() => invoke("update_restart").catch((e) => setBad(String(e)))}>
                  {t("updates_restart")}
                </button>
              ) : (
                <button className="b" onClick={() => invoke("update_start")}>
                  {t("updates_go")}
                </button>
              )}
            </div>
          )}
        </div>
      ) : (
        <>
          <div className="line">
            <p role="status" className={u.stage === "offline" ? "error" : undefined}>
              {u.updated ? t("updates_done", x) : t(calm, { x: version })}
            </p>
            <button className="b" disabled={u.stage === "looking"} onClick={() => invoke("update_look")}>
              {t("updates_look")}
            </button>
          </div>
          {u.updated && u.notes && <Notes text={u.notes} />}
        </>
      )}
      <Line title={t("updates_auto")} hint={t("updates_auto_hint")}>
        <Switch on={s.updates} label={t("updates_auto")} onChange={(updates) => change({ updates })} />
      </Line>
      <button className="link" onClick={() => invoke("open_site", { which: "changes" })}>
        {t("updates_past")}
      </button>
    </section>
  );
}
