import { useData } from "../data/context";
import type { MeteredSystem } from "../data/types";
import { Stepper, Switch } from "../ui/controls";
import { BYPASS } from "./Apps";

const SYSTEMS: [MeteredSystem, string, string, string][] = [
  ["linux", "This PC on Linux", "Set by the app", "Set it"],
  ["windows", "This PC on Windows", "Opens the right settings page; you flip it once", "Open settings"],
  ["android", "Phone, on home Wi-Fi", "Opens the Wi-Fi page; choose “Treat as metered”", "Open settings"],
];
const clamp = (n: number) => Math.min(50, Math.max(1, n));
const toggle = <T,>(list: T[], item: T) => (list.includes(item) ? list.filter((x) => x !== item) : [...list, item]);

export function Rules() {
  const [s, data] = useData();
  const rules = s.rules;
  const share = s.reading ? `${s.reading.todayShareGb.toFixed(1)} GB` : "its share";
  return (
    <div className="page">
      <h2>Rules</h2>
      {!s.features.acts ? (
        <p className="notice" role="status">Rules are saved, but warnings and pausing aren’t ready yet.</p>
      ) : (
        s.measuring !== "live" && <p className="notice" role="status">Rules are saved, but they only act while measuring is running.</p>
      )}
      <div className="cols">
        <section className="card">
          <h3>Warn me when this much is left</h3>
          <div className="chips">
            {[100, 50, 25, 10, 5].map((v) => (
              <button key={v} className="chip" aria-pressed={rules.warnAtGb.includes(v)} onClick={() => data.setRules({ warnAtGb: toggle(rules.warnAtGb, v) })}>{v} GB</button>
            ))}
          </div>
          <div className="line">
            <p><b>Going over today’s share</b><small>One warning on a day that passes {share}</small></p>
            <Switch on={rules.dailyWarning} label="Daily warning" flip={() => data.setRules({ dailyWarning: !rules.dailyWarning })} />
          </div>
          {s.features.bigGuard && <><div className="line">
            <p><b>Big download on the PC</b><small>Pause it and ask, once an app takes {rules.bigAtGb} GB in an hour</small></p>
            <Switch on={rules.bigGuard} label="Big download rule" flip={() => data.setRules({ bigGuard: !rules.bigGuard })} />
          </div>
          <Stepper text={`${rules.bigAtGb} GB`} less={() => data.setRules({ bigAtGb: clamp(rules.bigAtGb - 1) })} more={() => data.setRules({ bigAtGb: clamp(rules.bigAtGb + 1) })} /></>}
        </section>
        <section className="card">
          <h3>Save the last gigabytes</h3>
          <div className="line">
            <p><b>Pause apps at {rules.autoAtGb} GB left</b><small>{s.link?.role === "phone" ? "Lastgig asks, and you tap once. The apps chosen below keep their internet" : "Only the apps below, and what the system itself needs, keep their internet"}</small></p>
            <Switch on={rules.autoPause} label="Pause apps near the end" flip={() => data.setRules({ autoPause: !rules.autoPause })} />
          </div>
          <Stepper text={`${rules.autoAtGb} GB`} less={() => data.setRules({ autoAtGb: clamp(rules.autoAtGb - 1) })} more={() => data.setRules({ autoAtGb: clamp(rules.autoAtGb + 1) })} />
          <div className="chips">
            {(s.choices ?? s.apps.filter((a) => !a.group)).map((a) => (
              <button key={a.id} className="chip" aria-pressed={rules.allowed.includes(a.id)} onClick={() => data.setRules({ allowed: toggle(rules.allowed, a.id) })}>{a.name}</button>
            ))}
          </div>
          <p className="sub">{BYPASS}</p>
          {s.features.pausePhone && <div className="line">
            <p><b>Pause phone apps too</b><small>Uses Android’s one VPN slot, so another VPN can’t run at the same time</small></p>
            <Switch on={rules.pausePhone} label="Pause phone apps" flip={() => data.setRules({ pausePhone: !rules.pausePhone })} />
          </div>}
        </section>
        {s.features.metered && <section className="card wide">
          <h3>Tell each system your internet is limited</h3>
          <p className="sub">Windows holds back some updates, and many apps stop background downloads by themselves.</p>
          {SYSTEMS.map(([key, title, detail, action]) => (
            <div className="line" key={key}>
              <p><b>{title}</b><small>{detail}</small></p>
              <button className={s.metered[key] ? "btn quiet" : "btn"} onClick={() => data.setMetered(key)}>{s.metered[key] ? "Done" : action}</button>
            </div>
          ))}
        </section>}
      </div>
    </div>
  );
}
