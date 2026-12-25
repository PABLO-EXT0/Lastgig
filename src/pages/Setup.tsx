import { useState } from "react";
import { useData } from "../data/context";
import { gb1 } from "../data/derive";
import type { Device, DeviceState, Plan, ProviderResult } from "../data/types";
import { PhoneTest } from "../phone-test";
import { Stepper } from "../ui/controls";
import { Pairing } from "../ui/Pairing";
import { Updates } from "../ui/Updates";

function resultWords(r: ProviderResult) {
  switch (r.kind) {
    case "set": return `Set. ${gb1(r.otherGb)} GB of this month came from other devices.`;
    case "devices-counted-more": return "Set. Your devices counted more than your provider did, so the provider’s number is used.";
    case "saved": return "Saved. It shows once measuring is running.";
    case "no-plan": return "Set your plan first, with Change below.";
    case "failed": return `Not saved: ${r.reason}`;
    case "out-of-range": return `Type a number from 0 to ${r.maxGb}.`;
  }
}

const DEVICES: [Device, string, string][] = [
  ["pc", "PC", "Every app, live, with home and internet traffic apart"],
  ["phone", "Phone", "Every app’s total. Android doesn’t say what stayed at home, so the PC works that out for files between the two"],
];
const STATE: Record<DeviceState, { text: string; action?: string }> = {
  connected: { text: "Connected" },
  stopped: { text: "Not measuring" },
  "out-of-date": { text: "Not synced lately" },
  "not-paired": { text: "Not paired", action: "Pair" },
  "needs-permission": { text: "Needs permission", action: "Allow" },
};
const MAX_PLAN_GB = 100_000;
/** "1,5" is one and a half, "1,000" is a thousand. */
const parseGb = (text: string) => {
  const t = text.trim();
  return Number(/^[1-9]\d{0,2}(,\d{3})+$/.test(t) ? t.replace(/,/g, "") : t.replace(",", "."));
};

export function Setup() {
  const [s, data] = useData();
  const [typed, setTyped] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [editing, setEditing] = useState(false);
  const [size, setSize] = useState<string | null>(null);
  const [sizeError, setSizeError] = useState("");
  const plan = s.plan;
  // Until the user types, the field follows the live number, and is empty without one.
  const value = typed ?? (s.reading ? gb1(s.reading.leftGb) : "");
  const save = async () => {
    const number = value.trim() === "" ? NaN : Number(value.replace(",", "."));
    const result = await data.setProviderLeft(number);
    setMessage(resultWords(result));
    if (result.kind === "set" || result.kind === "saved" || result.kind === "devices-counted-more") setTyped(null);
  };
  const change = (next: Partial<Plan>) => { if (plan) data.setPlan({ ...plan, ...next }); };
  // Until a size is typed there is no plan, so the field starts empty rather
  // than with a made-up size that would replace the other device's.
  const sizeText = size ?? (plan ? String(plan.sizeGb) : "");
  const setSizeGb = (sizeGb: number) => {
    if (sizeGb !== plan?.sizeGb) data.setPlan({ resetDay: plan?.resetDay ?? 1, sizeGb });
    setSize(null);
    setSizeError("");
  };
  const saveSize = () => {
    if (size === null) return;
    const gb = parseGb(size);
    if (size.trim() === "") { setSize(null); setSizeError(""); }
    else if (gb >= 0.1 && gb <= MAX_PLAN_GB) setSizeGb(Math.round(gb * 1000) / 1000);
    else setSizeError("Type your plan size in GB, like 150.");
  };
  // One gigabyte more or less than what the field shows.
  const step = (by: number) => {
    const typed = parseGb(sizeText);
    const from = typed > 0 && typed <= MAX_PLAN_GB ? typed : plan?.sizeGb;
    if (from !== undefined) setSizeGb(Math.min(MAX_PLAN_GB, Math.max(Math.min(1, from), Math.round((from + by) * 1000) / 1000)));
  };

  return (
    <div className="page">
      <h2>Setup</h2>
      <div className="cols">
        {s.helper && (
          <section className="card wide">
            <h3>{s.helper.title}</h3>
            <p>{s.helper.text}</p>
            {s.helper.commands.length > 0 && <pre className="cmd">{s.helper.commands.join("\n")}</pre>}
          </section>
        )}
        <section className="card">
          <h3>What does your provider say is left?</h3>
          <p className="sub">Your provider’s count is the one that matters. Type it in now and then, and the gap shows what other devices used.</p>
          <form className="fix" onSubmit={(e) => { e.preventDefault(); void save(); }}>
            <input inputMode="decimal" value={value} onChange={(e) => setTyped(e.target.value)} aria-label="Gigabytes left" />
            <span>GB</span>
            <button className="btn">Set</button>
          </form>
          {message && <p className="msg" role="status">{message}</p>}
          <div className="line">
            <p>
              <b>Plan</b>
              <small>{plan ? `${plan.sizeGb} GB, starts again on day ${plan.resetDay}${s.reading ? `, in ${s.reading.daysLeft} days` : ""}` : "Not set yet"}</small>
            </p>
            <button className="btn quiet" onClick={() => { saveSize(); setEditing(!editing); }}>{editing ? "Done" : "Change"}</button>
          </div>
          {editing && (
            <>
              <form className="size" onSubmit={(e) => { e.preventDefault(); saveSize(); }}>
                <span className="step">
                  <button type="button" onClick={() => step(-1)} aria-label="Smaller plan">−</button>
                  <input inputMode="decimal" enterKeyHint="done" value={sizeText} placeholder="150" onChange={(e) => setSize(e.target.value)} onBlur={saveSize} aria-label="Plan size in GB" />
                  <button type="button" onClick={() => step(1)} aria-label="Bigger plan">+</button>
                </span>
                <span>GB</span>
                <button className="btn">Save</button>
              </form>
              {sizeError && <p className="msg" role="alert">{sizeError}</p>}
              {plan && (
                <div className="row">
                  <Stepper text={`Day ${plan.resetDay}`} lessLabel="Earlier reset day" moreLabel="Later reset day" less={() => change({ resetDay: plan.resetDay > 1 ? plan.resetDay - 1 : 31 })} more={() => change({ resetDay: plan.resetDay < 31 ? plan.resetDay + 1 : 1 })} />
                </div>
              )}
            </>
          )}
        </section>
        <section className="card">
          <h3>What each device can see</h3>
          {DEVICES.map(([key, title, detail]) => {
            const state = STATE[s.devices[key]];
            // With real pairing, the card below does the pairing.
            const action = s.link && s.devices[key] === "not-paired" ? undefined : state.action;
            return (
              <div className="line" key={key}>
                <p><b>{title}</b><small>{detail}</small></p>
                {action
                  ? <button className="btn" title={state.text} onClick={() => data.connectDevice(key)}>{action}</button>
                  : <span className="ok">{state.text}</span>}
              </div>
            );
          })}
          {s.features.router && <div className="line">
            <p><b>Router</b><small>Some routers share a total for the whole home. {s.router === "no-answer" ? "Yours didn’t answer, so keep typing the number in" : "Yours hasn’t been asked yet"}</small></p>
            <button className="btn quiet" onClick={() => data.askRouter()}>{s.router === "no-answer" ? "Ask again" : "Ask it"}</button>
          </div>}
        </section>
        <Pairing />
      </div>
      <Updates />
      <PhoneTest />
    </div>
  );
}
