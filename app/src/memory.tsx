import { CheckIcon } from "@phosphor-icons/react/dist/csr/Check";
import { PencilSimpleIcon } from "@phosphor-icons/react/dist/csr/PencilSimple";
import { XIcon } from "@phosphor-icons/react/dist/csr/X";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { day, invoke, t, useEvent } from "./lib";
import { Line, type Shared } from "./settings";
import { Switch } from "./ui";

type Fact = {
  id: number;
  kind: "name" | "language" | "app" | "way" | "nickname" | "routine";
  text: string;
  source: "said" | "guess" | "typed";
  fix: boolean;
  last: number;
  times: number;
  before?: string;
  sure: boolean;
};
const FEW = 8;

export function Memory({ s, set }: Shared) {
  const [facts, put] = useState<Fact[] | null>(null);
  const [all, setAll] = useState(false);
  const [bad, setBad] = useState("");
  const [text, setText] = useState("");
  const list = useRef<HTMLElement>(null);
  const id = useId();
  const read = () => void invoke<Fact[]>("memory_list").then(put);
  useEffect(read, []);
  useEvent("memory", read);

  // Al sacar uno, quien usa el teclado sigue en la lista.
  const remove = (f: Fact) =>
    invoke<Fact[]>("memory_remove", { id: f.id }).then((l) => {
      put(l);
      list.current?.focus();
    });
  const confirm = (f: Fact) => invoke<Fact[]>("memory_confirm", { id: f.id }).then(put);
  const sure = facts?.filter((f) => f.sure) ?? [];
  const guess = facts?.filter((f) => !f.sure) ?? [];
  return (
    <>
      <section>
        <p>{t("mem_from")}</p>
        <Line title={t("mem_learn")} hint={t("mem_learn_hint")}>
          <Switch on={s.memory.learn} label={t("mem_learn")} onChange={(learn) => set({ memory: { ...s.memory, learn } })} />
        </Line>
        <Line title={t("mem_outside")} hint={t("mem_outside_hint")}>
          <Switch on={s.memory.outside} label={t("mem_outside")} onChange={(outside) => set({ memory: { ...s.memory, outside } })} />
        </Line>
      </section>
      <section ref={list} tabIndex={-1} aria-label={t("mem_sure")}>
        <h2>{t(facts && !sure.length ? "mem_none" : "mem_sure")}</h2>
        {facts && !sure.length && <p className="soft">{t("mem_none_text")}</p>}
        <Facts items={all ? sure : sure.slice(0, FEW)} put={put} remove={remove} />
        {sure.length > FEW && (
          <button className="link" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? t("models_hide") : t("sites_show", { n: sure.length })}
          </button>
        )}
        <form
          className="inline"
          onSubmit={(e) => {
            e.preventDefault();
            invoke<Fact[]>("memory_write", { id: null, text }).then(
              (l) => {
                put(l);
                setText("");
                setBad("");
              },
              (x) => setBad(String(x)),
            );
          }}
        >
          <label htmlFor={id}>{t("mem_add")}</label>
          <input id={id} className="f" autoComplete="off" maxLength={160} value={text} onChange={(e) => setText(e.target.value)} aria-invalid={Boolean(bad)} aria-describedby={`${id}h`} />
          <button className="b" disabled={!text.trim()}>
            {t("mem_add_go")}
          </button>
          <p id={`${id}h`} className={bad ? "error" : "soft"} role={bad ? "alert" : undefined}>
            {t(bad || "mem_add_example")}
          </p>
        </form>
      </section>
      {guess.length > 0 && (
        <section>
          <h2>{t("mem_guess")}</h2>
          <p className="soft">{t("mem_guess_hint")}</p>
          <Facts items={guess} put={put} remove={remove} confirm={confirm} />
        </section>
      )}
      <section>
        <Export none={!facts?.length} />
        <Clear none={!facts?.length} done={put} />
      </section>
    </>
  );
}

function Facts({ items, put, remove, confirm }: { items: Fact[]; put: (l: Fact[]) => void; remove: (f: Fact) => void; confirm?: (f: Fact) => void }) {
  const [edit, setEdit] = useState<number | null>(null);
  if (!items.length) return null;
  return (
    <ul className="facts">
      {items.map((f) =>
        edit === f.id ? (
          <Edit
            key={f.id}
            f={f}
            done={(l) => {
              if (l) put(l);
              setEdit(null);
            }}
          />
        ) : (
          <li key={f.id}>
            <div>
              <p>{f.text}</p>
              <small>{about(f)}</small>
            </div>
            {confirm && (
              <Small label={t("mem_yes_x", { x: f.text })} title={t("mem_yes")} go={() => confirm(f)}>
                <CheckIcon size={16} weight="bold" />
              </Small>
            )}
            {/* El idioma sale de contar: si está mal, se borra. */}
            {f.kind !== "language" && (
              <Small label={t("mem_edit_x", { x: f.text })} title={t("mem_edit")} go={() => setEdit(f.id)}>
                <PencilSimpleIcon size={16} weight="bold" />
              </Small>
            )}
            <Small label={t("mem_delete_x", { x: f.text })} title={t("mem_delete")} go={() => remove(f)}>
              <XIcon size={15} weight="bold" />
            </Small>
          </li>
        ),
      )}
    </ul>
  );
}

/** Qué es, cómo lo supo y cuándo. */
function about(f: Fact) {
  const how = t(f.source === "typed" ? "mem_typed" : f.fix ? "mem_fixed" : f.source === "said" ? "mem_said" : "mem_noticed");
  return [t(f.kind === "app" ? "mem_apps" : `mem_${f.kind}`), t("mem_on", { how, when: day(f.last) }), f.times > 1 && t("mem_times", { n: f.times }), f.before && t("mem_before", { x: f.before })].filter(Boolean).join(". ");
}

function Small({ label, title, go, children }: { label: string; title: string; go: () => void; children: ReactNode }) {
  return (
    <button className="icon" aria-label={label} title={title} onClick={go}>
      {children}
    </button>
  );
}

function Edit({ f, done }: { f: Fact; done: (l?: Fact[]) => void }) {
  const [text, setText] = useState(f.text);
  const [bad, setBad] = useState("");
  return (
    <li>
      <form
        className="edit"
        onSubmit={(e) => {
          e.preventDefault();
          invoke<Fact[]>("memory_write", { id: f.id, text }).then(done, (x) => setBad(String(x)));
        }}
        onKeyDown={(e) => e.key === "Escape" && done()}
      >
        <input className="f" autoFocus autoComplete="off" maxLength={160} aria-label={t("mem_edit_x", { x: f.text })} aria-invalid={Boolean(bad)} value={text} onChange={(e) => setText(e.target.value)} />
        <button type="button" className="b" onClick={() => done()}>
          {t("cancel")}
        </button>
        <button className="b" disabled={!text.trim()}>
          {t("save")}
        </button>
        {bad && (
          <p className="error" role="alert">
            {t(bad)}
          </p>
        )}
      </form>
    </li>
  );
}

function Export({ none }: { none: boolean }) {
  const [said, setSaid] = useState("");
  return (
    <Line title={t("mem_export")} hint={t("mem_export_hint")}>
      {said && !none && (
        <span className={said === "mem_export_done" ? "state" : "error"} role="status">
          {t(said)}
        </span>
      )}
      <button className="b" disabled={none} onClick={() => invoke<boolean>("memory_export").then((ok) => setSaid(ok ? "mem_export_done" : ""), (x) => setSaid(String(x)))}>
        {t("mem_export")}
      </button>
    </Line>
  );
}

function Clear({ none, done }: { none: boolean; done: (l: Fact[]) => void }) {
  const [sure, setSure] = useState(false);
  return (
    <>
      <Line title={t("mem_clear")} hint={t("mem_clear_hint")}>
        {!sure && (
          <button className="b bad" disabled={none} onClick={() => setSure(true)}>
            {t("mem_clear_go")}
          </button>
        )}
      </Line>
      {sure && (
        <div className="note" role="alertdialog" aria-label={t("mem_clear")}>
          <p>{t("mem_clear_sure")}</p>
          <div className="answers">
            <button className="b" autoFocus onClick={() => setSure(false)}>
              {t("cancel")}
            </button>
            <button
              className="b bad"
              onClick={() =>
                invoke<Fact[]>("memory_clear").then((l) => {
                  done(l);
                  setSure(false);
                })
              }
            >
              {t("mem_clear_go")}
            </button>
          </div>
        </div>
      )}
    </>
  );
}
