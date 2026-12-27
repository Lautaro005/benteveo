import { PlusIcon } from "@phosphor-icons/react/dist/csr/Plus";
import { useEffect, useId, useState } from "react";
import { invoke, num, t, type Advice, type Model, type Provider, type Row, type Settings } from "./lib";
import { Line, type Shared } from "./settings";
import { Caps, Gets, Leaves, Switch } from "./ui";

/** Cada proveedor contesta por su cuenta: el que tarda no demora a los demás. */
function useProviders() {
  const [rows, setRows] = useState<Row[]>([]);
  const [found, setFound] = useState<Record<string, Provider>>({});
  const put = (p: Provider | null) => p && setFound((f) => ({ ...f, [p.base]: p }));
  const read = (base: string) => invoke<Provider | null>("provider", { base }).then(put);
  const all = () =>
    invoke<Row[]>("provider_list").then((r) => {
      setRows(r);
      r.forEach((x) => void read(x.base));
    });
  useEffect(() => {
    void all();
  }, []);
  // Al volver de abrir un programa o de iniciar sesión, se mira de nuevo lo que no andaba.
  useEffect(() => {
    const again = () => Object.values(found).forEach((p) => !["ready", "nokey"].includes(p.state) && void read(p.base));
    addEventListener("focus", again);
    return () => removeEventListener("focus", again);
  }, [found]);
  return { rows, found, put, all };
}

export function Models({ s, status, put: putSettings }: Shared) {
  const { rows, found, put, all } = useProviders();
  const [advice, setAdvice] = useState<Advice | null>(null);
  const [adding, setAdding] = useState(false);
  useEffect(() => {
    void invoke<Advice>("advice").then(setAdvice);
  }, [found]);

  const group = (title: string, hint: string, list: Row[], more?: React.ReactNode) => (
    <section>
      <h2>{t(title)}</h2>
      <p className="soft">{t(hint)}</p>
      {list.map((r) => (
        <One key={r.base} row={found[r.base] ?? r} s={s} inUse={status.slot} put={put} putSettings={putSettings} again={all} />
      ))}
      {more}
    </section>
  );
  const kinds = (...k: string[]) => rows.filter((r) => k.includes(r.kind));
  const list = Object.values(found);
  return (
    <>
      <section>
        <Role role="model" s={s} list={list} auto={advice?.name ?? null} put={putSettings} />
        <Role role="eyes" s={s} list={list} auto={null} put={putSettings} />
        {status.outside || status.looks ? (
          <Leaves status={status} memory={s.memory.outside} />
        ) : (
          <div className="note leaves">
            <strong>{t("cloud_hint")}</strong>
            <p>{t("w4_out_text")}</p>
          </div>
        )}
        {advice && (
          <p className="soft" role="status">
            {advice.measured && advice.name
              ? t("advice_best", { g: advice.gigas, x: advice.name })
              : advice.download
                ? t("advice_get", { g: advice.gigas, x: advice.download })
                : advice.name
                  ? t("advice_other", { g: advice.gigas, x: advice.name })
                  : t("advice_none", { g: advice.gigas })}
          </p>
        )}
        <p className="soft">{t("try_hint")}</p>
      </section>
      {group("on_this_mac", "on_this_mac_hint", rows.filter((r) => r.local && !r.own))}
      {group("with_account", "with_account_hint", kinds("claudecode", "codex"))}
      {group("with_key", "with_key_hint", kinds("anthropic", "openai", "gemini", "cheaperinference"))}
      <section>
        <h2>{t("server_title")}</h2>
        <p className="soft">{t("server_hint")}</p>
        {rows
          .filter((r) => r.own)
          .map((r) => (
            <One key={r.base} row={found[r.base] ?? r} s={s} inUse={status.slot} put={put} putSettings={putSettings} again={all} />
          ))}
        {adding ? (
          <AddServer
            done={() => {
              setAdding(false);
              void all();
            }}
          />
        ) : (
          <button className="b" onClick={() => setAdding(true)}>
            <PlusIcon size={16} weight="bold" />
            {t("server_add")}
          </button>
        )}
      </section>
    </>
  );
}

/** Qué modelo hace cada cosa. Uno que no corre acá se elige recién después de leer qué recibe. */
function Role({ role, s, list, auto, put }: { role: "model" | "eyes"; s: Settings; list: Provider[]; auto: string | null; put: (s: Settings) => void }) {
  const [wait, setWait] = useState<{ p: Provider; m: Model } | null>(null);
  const [bad, setBad] = useState("");
  const label = t(role === "model" ? "who_decides" : "who_looks");
  const slot = s[role];
  const groups = list.map((p) => ({ p, models: p.models.filter((m) => m.on && (role === "model" || m.skills.points || (!m.trial && m.skills.sees))) })).filter((g) => g.models.length);
  const known = !slot || groups.some((g) => g.models.some((m) => m.slot === slot));
  const choose = (to: string | null, agree = false) =>
    invoke<Settings>("model_choose", { slot: to, eyes: role === "eyes", agree }).then(
      (n) => {
        put(n);
        setWait(null);
        setBad("");
      },
      (e) => setBad(String(e)),
    );
  return (
    <>
      <Line title={label} hint={t(role === "model" ? "who_decides_hint" : "who_looks_hint")}>
        <select
          className="f"
          aria-label={label}
          value={wait?.m.slot ?? slot ?? ""}
          onChange={(e) => {
            const to = e.target.value;
            const p = list.find((x) => x.models.some((m) => m.slot === to));
            const m = p?.models.find((x) => x.slot === to);
            const ask = p && m && (!p.local || m.away) && !p.agreed && !(role === "eyes" && p.agreed_eyes);
            setWait(ask ? { p, m } : null);
            if (!ask) void choose(to || null);
          }}
        >
          <option value="">{auto ? t("auto_is", { x: auto }) : t("auto")}</option>
          {!known && slot && <option value={slot}>{slot.split("|")[1]}</option>}
          {groups.map(({ p, models }) => (
            <optgroup key={p.base} label={p.name}>
              {models.map((m) => (
                <option key={m.slot} value={m.slot}>
                  {m.name}
                </option>
              ))}
            </optgroup>
          ))}
        </select>
      </Line>
      {wait && (
        <div className="note" role="alertdialog" aria-label={t("agree_title", { m: wait.m.name, x: wait.p.to })}>
          <div>
            <strong>{t("agree_title", { m: wait.m.name, x: wait.p.to })}</strong>
            <Gets x={wait.p.to} eyes={role === "eyes"} memory={s.memory.outside} />
          </div>
          <div className="answers">
            <button className="b" autoFocus onClick={() => setWait(null)}>
              {t("cancel")}
            </button>
            <button className="b give" onClick={() => choose(wait.m.slot, true)}>
              {t("agree_yes", { m: wait.m.name })}
            </button>
          </div>
        </div>
      )}
      {bad && (
        <p className="error" role="alert">
          {t(bad)}
        </p>
      )}
    </>
  );
}

type OneProps = { row: Row | Provider; s: Settings; inUse: string | null; put: (p: Provider | null) => void; putSettings: (s: Settings) => void; again: () => void };

function One({ row, s, inUse, put, putSettings, again }: OneProps) {
  const p = "state" in row ? row : null;
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState(false);
  const [working, setWorking] = useState(false);
  const state = p?.state ?? "loading";
  const models = p?.models ?? [];
  const wide = row.local || models.length <= 3;

  const fix = () => {
    setWorking(true);
    void invoke<Provider | null>("provider_fix", { base: row.base })
      .then(put)
      .finally(() => setWorking(false));
  };
  const toggle = (m: Model, on: boolean) => {
    put({ ...p!, models: models.map((x) => (x.slot === m.slot ? { ...x, on } : x)) });
    void invoke<Settings>("model_toggle", { slot: m.slot, on }).then(putSettings);
  };
  const act = { off: "fix_off", missing: "fix_missing", login: "fix_login", limit: "fix_page", error: "fix_retry", empty: "fix_retry" }[state];
  const status = state === "off" && row.own ? t("st_off_own") : state === "error" && p?.detail ? p.detail : t(`st_${state}`);

  return (
    <div className="provider" aria-busy={!p || working}>
      <div className="line">
        <div>
          <h3>{row.name}</h3>
          <small>{status}</small>
        </div>
        {act && !(row.own && state === "off") && (
          <button className="b small" disabled={working} onClick={fix}>
            {t(act)}
          </button>
        )}
        {row.own && state === "off" && (
          <button className="b small" disabled={working} onClick={fix}>
            {t("fix_retry")}
          </button>
        )}
        {row.needs_key && !editing && (
          <button className="b small" onClick={() => setEditing(true)}>
            {t(row.has_key ? "key_change" : "key_add")}
          </button>
        )}
        {!wide && (
          <button className="b small" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? t("models_hide") : t("models_show", { n: models.length })}
          </button>
        )}
        {row.own && (
          <button className="b small" aria-label={`${t("server_remove")}: ${row.name}`} onClick={() => void invoke("server_remove", { base: row.base }).then(again)}>
            {t("remove")}
          </button>
        )}
      </div>
      {editing && (
        <Key
          row={row}
          done={(n) => {
            setEditing(false);
            put(n ?? null);
          }}
        />
      )}
      {(wide || open) && models.map((m) => <ModelLine key={m.slot} m={m} to={row.to} now={m.slot === inUse || m.slot === s.eyes} toggle={(on) => toggle(m, on)} tried={(n) => put({ ...p!, models: models.map((x) => (x.slot === n.slot ? n : x)) })} />)}
    </div>
  );
}

function ModelLine({ m, to, now, toggle, tried }: { m: Model; to: string; now: boolean; toggle: (on: boolean) => void; tried: (m: Model) => void }) {
  const [trying, setTrying] = useState(false);
  const [bad, setBad] = useState("");
  const facts = m.on
    ? (now ? `${t("m_now")}. ` : "") +
      (m.away ? `${t("m_away", { x: to })}. ` : "") +
      [...(m.trial ? [t("m_time", { s: num(m.trial.first_ms / 1000, 1) }), t("m_right", { n: m.trial.right })] : [t("m_untried")]), m.context && t("m_context", { n: num(m.context) })].filter(Boolean).join(", ")
    : t("m_off");
  return (
    <div className="model" data-off={!m.on || undefined}>
      <div>
        <strong>{m.name}</strong>
        {bad ? (
          <small className="error" role="alert">
            {bad}
          </small>
        ) : (
          <small>{facts}</small>
        )}
      </div>
      {m.on && <Caps skills={m.skills} />}
      {m.on && (
        <button
          className="b small"
          disabled={trying}
          aria-label={`${t(trying ? "trying" : "try")} ${m.name}`}
          onClick={() => {
            setTrying(true);
            setBad("");
            invoke<Model>("model_try", { slot: m.slot })
              .then(tried, (e) => setBad(t(String(e))))
              .finally(() => setTrying(false));
          }}
        >
          {t(trying ? "trying" : "try")}
        </button>
      )}
      <Switch on={m.on} label={t("toggle_model", { x: m.name })} onChange={toggle} />
    </div>
  );
}

function Key({ row, done }: { row: Row; done: (p?: Provider | null) => void }) {
  const id = useId();
  const [key, setKey] = useState("");
  const [bad, setBad] = useState("");
  const save = (k: string) => invoke<Provider | null>("key", { base: row.base, key: k }).then(done, (e) => setBad(String(e)));
  return (
    <form
      className="note form"
      onSubmit={(e) => {
        e.preventDefault();
        if (key.trim()) void save(key);
      }}
    >
      <label htmlFor={id}>{t("key_of", { x: row.name })}</label>
      <input id={id} className="f" type="password" autoComplete="off" autoFocus value={key} onChange={(e) => setKey(e.target.value)} aria-invalid={Boolean(bad)} aria-describedby={bad ? `${id}e` : undefined} />
      {bad && (
        <p id={`${id}e`} className="error" role="alert">
          {t(bad)}
        </p>
      )}
      <div className="answers">
        <button type="button" className="link" onClick={() => invoke("key_page", { base: row.base })}>
          {t("key_where")}
        </button>
        {row.has_key && (
          <button type="button" className="b small bad" onClick={() => save("")}>
            {t("key_remove")}
          </button>
        )}
        <button type="button" className="b small" onClick={() => done(null)}>
          {t("cancel")}
        </button>
        <button className="b small" disabled={!key.trim()}>
          {t("save")}
        </button>
      </div>
    </form>
  );
}

function AddServer({ done }: { done: () => void }) {
  const id = useId();
  const [address, setAddress] = useState("");
  const [key, setKey] = useState("");
  const [bad, setBad] = useState("");
  return (
    <form
      className="note form"
      onSubmit={(e) => {
        e.preventDefault();
        invoke("server_add", { address, key }).then(done, (x) => setBad(String(x)));
      }}
    >
      <label htmlFor={`${id}a`}>{t("server_address")}</label>
      <input id={`${id}a`} className="f" autoFocus spellCheck={false} autoComplete="off" value={address} onChange={(e) => setAddress(e.target.value)} aria-invalid={Boolean(bad)} aria-describedby={`${id}h`} />
      <p id={`${id}h`} className={bad ? "error" : "soft"} role={bad ? "alert" : undefined}>
        {t(bad || "server_example")}
      </p>
      <label htmlFor={`${id}k`}>{t("server_key")}</label>
      <input id={`${id}k`} className="f" type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} />
      <div className="answers">
        <button type="button" className="b small" onClick={done}>
          {t("cancel")}
        </button>
        <button className="b small" disabled={!address.trim()}>
          {t("save")}
        </button>
      </div>
    </form>
  );
}
