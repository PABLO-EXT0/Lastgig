// The app sets up its own helper: a prompt on first start, and a card in Setup.
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, type CSSProperties } from "react";

export interface Seen {
  state: "ok" | "missing" | "outdated" | "unavailable";
  removable: boolean;
}

export interface Outcome {
  result: "done" | "cancelled" | "no-prompt" | "failed";
  message: string;
  command: string | null;
}

export type Act = "helper_install" | "helper_remove";

interface Props {
  seen: Seen;
  busy: boolean;
  outcome: Outcome | null;
  act: (what: Act) => void;
}

const WORDS = {
  missing: {
    title: "One thing to set up",
    text: "Lastgig measures and pauses through a small helper that came with it. Your computer will ask for your password once.",
    button: "Install helper",
  },
  outdated: {
    title: "The helper needs an update",
    text: "The installed helper doesn’t match this copy of Lastgig. Your computer will ask for your password once.",
    button: "Update helper",
  },
};

const COMMAND: CSSProperties = {
  margin: 0, padding: 10, borderRadius: 8, background: "#0007", color: "#f2ede3",
  whiteSpace: "pre-wrap", wordBreak: "break-all", userSelect: "all", fontSize: 12, maxHeight: 160, overflow: "auto",
};

function Said({ outcome }: { outcome: Outcome | null }) {
  if (!outcome || outcome.result === "done") return null;
  const { message, command } = outcome;
  return (
    <>
      <p role="status">{message}</p>
      {command && (
        <>
          <pre style={COMMAND}>{command}</pre>
          <button className="btn quiet" onClick={() => void navigator.clipboard?.writeText(command)}>Copy</button>
        </>
      )}
    </>
  );
}

export function HelperPrompt({ seen, busy, outcome, act, later }: Props & { later: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = box.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  if (seen.state !== "missing" && seen.state !== "outdated") return null;
  const words = WORDS[seen.state];
  return (
    <dialog className="sheet" ref={box} aria-labelledby="helper-title" onCancel={(e) => { e.preventDefault(); later(); }}>
      <h3 id="helper-title">{words.title}</h3>
      <p>{words.text}</p>
      <Said outcome={outcome} />
      <div className="row">
        <button className="btn" disabled={busy} onClick={() => act("helper_install")}>{busy ? "Waiting for your password…" : words.button}</button>
        <button className="btn quiet" disabled={busy} onClick={later}>Not now</button>
      </div>
    </dialog>
  );
}

export function HelperCard({ seen, busy, outcome, act }: Props) {
  const wanted = seen.state === "missing" || seen.state === "outdated" ? WORDS[seen.state] : null;
  if (!wanted && !seen.removable) return null;
  return (
    <div className="page">
      <section className="card">
        <h3>Measuring helper</h3>
        <p><small>{wanted ? wanted.text : "Installed. Removing it stops the measuring and lifts every pause."}</small></p>
        <Said outcome={outcome} />
        <div className="row">
          {wanted && <button className="btn" disabled={busy} onClick={() => act("helper_install")}>{wanted.button}</button>}
          {seen.removable && <button className="btn quiet" disabled={busy} onClick={() => act("helper_remove")}>Remove helper</button>}
        </div>
      </section>
    </div>
  );
}

/** `setup` is true on the Setup page, where the card lives. */
export function HelperSetup({ setup }: { setup: boolean }) {
  const [seen, setSeen] = useState<Seen | null>(null);
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [later, setLater] = useState(false);

  // In a plain browser there is no app to ask, and nothing is shown.
  const look = () => invoke<Seen>("helper_state").then(setSeen).catch(() => {});
  useEffect(() => { void look(); }, []);
  // The message belongs to the page it was asked for on.
  useEffect(() => { if (!busy) setOutcome(null); }, [setup]);

  const act = (what: Act) => {
    setBusy(true);
    setOutcome(null);
    // Having removed it, don't ask to put it straight back.
    if (what === "helper_remove") setLater(true);
    void invoke<Outcome>(what)
      .catch((e): Outcome => ({ result: "failed", message: String(e), command: null }))
      .then(async (o) => {
        setOutcome(o);
        await look();
        setBusy(false);
      });
  };

  if (!seen) return null;
  const props = { seen, busy, outcome, act };
  const asking = !later && !setup && (seen.state === "missing" || seen.state === "outdated");
  return (
    <>
      {asking && <HelperPrompt {...props} later={() => setLater(true)} />}
      {setup && <HelperCard {...props} />}
    </>
  );
}
