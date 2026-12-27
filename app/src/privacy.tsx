import { XIcon } from "@phosphor-icons/react/dist/csr/X";
import { useEffect, useId, useState } from "react";
import { invoke, num, t, when } from "./lib";
import { Line, type Shared } from "./settings";
import { Leaves } from "./ui";

type Item = { id: string; name: string; own: boolean };
type Blocked = { apps: Item[]; sites: Item[]; others: { id: string; name: string }[] };
type Entry = { at: number; model: string | null; ok: boolean; stopped: boolean; did: string[]; seconds: number };

export function Privacy({ s, status }: Shared) {
  const [b, setB] = useState<Blocked | null>(null);
  const [bad, setBad] = useState("");
  const [site, setSite] = useState("");
  const [all, setAll] = useState(false);
  const id = useId();
  useEffect(() => {
    void invoke<Blocked>("blocked").then(setB);
  }, []);
  const block = (item: { id: string; name: string }, isSite: boolean, on: boolean) =>
    invoke<Blocked>("block", { ...item, site: isSite, on }).then(
      (n) => {
        setB(n);
        setBad("");
        if (isSite && on) setSite("");
      },
      (e) => setBad(String(e)),
    );
  const sites = b?.sites ?? [];
  const few = 6;
  return (
    <>
      <section>
        {status.outside || status.looks ? <Leaves status={status} memory={s.memory.outside} /> : <p>{status.model ? t("goes_nowhere", { m: status.model }) : t("goes_unknown")}</p>}
      </section>
      <section>
        <h2>{t("block_apps")}</h2>
        <p className="soft">{t("block_hint")}</p>
        {b && !b.apps.length && <p className="soft">{t("block_none")}</p>}
        <Tags items={b?.apps ?? []} remove={(x) => block(x, false, false)} />
        <select
          className="f"
          aria-label={t("block_app_add")}
          value=""
          onChange={(e) => {
            const x = b?.others.find((o) => o.id === e.target.value);
            if (x) void block(x, false, true);
          }}
        >
          <option value="" disabled>
            {t("block_app_add")}
          </option>
          {b?.others.map((o) => (
            <option key={o.id} value={o.id}>
              {o.name}
            </option>
          ))}
        </select>
      </section>
      <section>
        <h2>{t("block_sites")}</h2>
        <Tags items={all ? sites : sites.slice(0, few)} remove={(x) => block(x, true, false)} />
        {sites.length > few && (
          <button className="link" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? t("models_hide") : t("sites_show", { n: sites.length })}
          </button>
        )}
        <form
          className="inline"
          onSubmit={(e) => {
            e.preventDefault();
            void block({ id: site, name: site }, true, true);
          }}
        >
          <label htmlFor={id}>{t("block_site_add")}</label>
          <input id={id} className="f" spellCheck={false} autoComplete="off" autoCapitalize="off" value={site} onChange={(e) => setSite(e.target.value)} aria-invalid={Boolean(bad)} aria-describedby={`${id}h`} />
          <button className="b" disabled={!site.trim()}>
            {t("block")}
          </button>
          <p id={`${id}h`} className={bad ? "error" : "soft"} role={bad ? "alert" : undefined}>
            {t(bad || "block_site_example")}
          </p>
        </form>
      </section>
      <Log />
      <Wipe />
    </>
  );
}

function Tags({ items, remove }: { items: Item[]; remove: (x: Item) => void }) {
  if (!items.length) return null;
  return (
    <ul className="tags">
      {items.map((x) => (
        <li key={x.id}>
          <span>{x.name}</span>
          <button aria-label={t("unblock", { x: x.name })} title={t("unblock", { x: x.name })} onClick={() => remove(x)}>
            <XIcon size={13} weight="bold" />
          </button>
        </li>
      ))}
    </ul>
  );
}

function Log() {
  const [log, setLog] = useState<Entry[] | null>(null);
  const [n, setN] = useState(6);
  useEffect(() => {
    const read = () => void invoke<Entry[]>("log_read").then(setLog);
    read();
    addEventListener("focus", read);
    return () => removeEventListener("focus", read);
  }, []);
  return (
    <section>
      <Line title={t("log")} hint={t("log_hint")}>
        {Boolean(log?.length) && (
          <button className="b" onClick={() => void invoke("log_clear").then(() => setLog([]))}>
            {t("log_clear")}
          </button>
        )}
      </Line>
      {log && !log.length && <p className="soft">{t("log_none")}</p>}
      {Boolean(log?.length) && (
        <ol className="log">
          {log!.slice(0, n).map((e, i) => (
            <li key={`${e.at}-${i}`}>
              <time dateTime={new Date(e.at).toISOString()}>{when(e.at)}</time>
              <span>
                {e.did.length ? e.did.join(", ") : t("log_nothing")}
                <small>{[e.stopped ? t("log_stopped") : !e.ok && t("log_failed"), t("seconds", { s: num(e.seconds, 1) }), e.model].filter(Boolean).join(". ")}</small>
              </span>
            </li>
          ))}
        </ol>
      )}
      {log && log.length > n && (
        <button className="link" onClick={() => setN(log.length)}>
          {t("sites_show", { n: log.length })}
        </button>
      )}
    </section>
  );
}

function Wipe() {
  const [sure, setSure] = useState(false);
  return (
    <section>
      <Line title={t("wipe")} hint={t("wipe_hint")}>
        {!sure && (
          <button className="b bad" onClick={() => setSure(true)}>
            {t("wipe_go")}
          </button>
        )}
      </Line>
      {sure && (
        <div className="note" role="alertdialog" aria-label={t("wipe")}>
          <p>{t("wipe_sure")}</p>
          <div className="answers">
            <button className="b" autoFocus onClick={() => setSure(false)}>
              {t("cancel")}
            </button>
            <button className="b bad" onClick={() => invoke("wipe")}>
              {t("wipe_go")}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
