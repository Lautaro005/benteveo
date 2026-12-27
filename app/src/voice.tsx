import { useEffect, useState } from "react";
import { invoke, t, type Read, type VoiceInfo } from "./lib";
import { Line, type Shared } from "./settings";
import { Give, Pick, Switch } from "./ui";

/** Cómo me escucha y cómo me contesta. */
export function Voice({ s, status, set }: Shared) {
  const [info, setInfo] = useState<VoiceInfo | null>(null);
  const [playing, setPlaying] = useState(false);
  const [bad, setBad] = useState(false);
  const v = s.voice;
  const put = (change: Partial<typeof v>) => set({ voice: { ...v, ...change } });
  // Un modelo o un permiso nuevo cambian lo que se puede elegir.
  useEffect(() => {
    const look = () => void invoke<VoiceInfo>("voice_info").then(setInfo);
    look();
    addEventListener("focus", look);
    return () => removeEventListener("focus", look);
  }, [status.mic, status.slot, v]);
  if (!info) return <p role="status">{t("voice_looking")}</p>;

  const sample = () => {
    setBad(false);
    setPlaying(!playing);
    if (playing) return void invoke("voice_hush");
    void invoke<boolean>("voice_sample").then((ok) => {
      setPlaying((still) => (setBad(still && !ok), false));
    });
  };
  const own = info.voices.filter((x) => x.model);
  const mac = info.voices.filter((x) => !x.model);

  return (
    <>
      <section>
        <h2>{t("voice_in")}</h2>
        {!info.ears.length && (
          <div className="note">
            <p>
              <strong>{t("voice_get")}</strong> {t("voice_get_text")}
            </p>
            <button className="b" onClick={() => invoke("open_site", { which: "omni" })}>
              {t("voice_get_go")}
            </button>
          </div>
        )}
        <Line title={t("perm_mic")} hint={t("p_mic")}>
          <Give which="mic" on={status.mic === "yes"} first={status.mic === "new"} />
        </Line>
        {info.ears.length > 0 && (
          <Line title={t("voice_ear")} hint={t("voice_ear_hint")}>
            <select className="f" aria-label={t("voice_ear")} value={v.ear ?? ""} onChange={(e) => put({ ear: e.target.value || null })}>
              <option value="">{t("auto_is", { x: info.ear ?? "" })}</option>
              {info.ears.map(([slot, name]) => (
                <option key={slot} value={slot}>
                  {name}
                </option>
              ))}
            </select>
          </Line>
        )}
        <Line title={t("voice_lang")}>
          <select className="f" aria-label={t("voice_lang")} value={v.lang ?? ""} onChange={(e) => put({ lang: e.target.value || null })}>
            <option value="">{t("voice_lang_auto")}</option>
            {info.langs.map(([k, name]) => (
              <option key={k} value={k}>
                {name}
              </option>
            ))}
          </select>
        </Line>
        <Line title={t("voice_open")} hint={t("voice_open_hint")}>
          <Switch on={v.open} label={t("voice_open")} onChange={(open) => put({ open })} />
        </Line>
        <p className="soft">{t("voice_yes")}</p>
      </section>
      <section>
        <h2>{t("voice_out")}</h2>
        <Line title={t("voice_read")} hint={info.own ? undefined : t("voice_own_none")}>
          <Pick
            label={t("voice_read")}
            value={v.read ?? info.reads}
            options={(["never", "reply", "always"] as Read[]).map((x) => [x, t(`voice_read_${x}`)])}
            onChange={(read) => put({ read })}
          />
        </Line>
        <Line title={t("voice_voice")}>
          <select className="f" aria-label={t("voice_voice")} value={v.voice ?? ""} onChange={(e) => put({ voice: e.target.value || null })}>
            <option value="">{t("voice_auto")}</option>
            {own.map((x) => (
              <option key={x.id} value={x.id}>
                {x.model}, {["female", "male"].includes(x.name) ? t(`voice_${x.name}`) : x.name}
              </option>
            ))}
            {mac.length > 0 && (
              <optgroup label="macOS">
                {mac.map((x) => (
                  <option key={x.id} value={x.id}>
                    {x.name} ({x.lang})
                  </option>
                ))}
              </optgroup>
            )}
          </select>
        </Line>
        <Line title={t("voice_speed")}>
          <Pick label={t("voice_speed")} value={v.speed} options={(["slow", "normal", "fast"] as const).map((x) => [x, t(`voice_${x}`)])} onChange={(speed) => put({ speed })} />
        </Line>
        <button className="b" onClick={sample}>
          {t(playing ? "hush" : "voice_sample")}
        </button>
        {bad && (
          <p className="error" role="alert">
            {t("voice_failed")}
          </p>
        )}
      </section>
    </>
  );
}
