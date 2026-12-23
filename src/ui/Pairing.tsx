import { useState } from "react";
import { createPortal } from "react-dom";
import { useData } from "../data/context";

/** Pairing the two devices, and removing the other one. */
export function Pairing() {
  const [s, data] = useData();
  const [typed, setTyped] = useState("");
  const link = s.link;
  const actions = data.link;
  if (!link || !actions) return null;
  const phone = link.role === "phone";
  const other = phone ? "PC" : "phone";

  return (
    <section className="card wide">
      <h3>{phone ? "Your PC" : "Your phone"}</h3>
      <p className="sub">
        {phone
          ? "Both on the same home Wi-Fi. They trade totals while Lastgig is open here and on the PC."
          : "Both on the same home network. The phone sends its totals while Lastgig is open on it."}
      </p>
      {link.devices.map((d) => (
        <div className="line" key={d.key}>
          <p>
            <b>{d.name || "A phone with no name"}</b>
            <small>{link.syncedAt ? `Last synced ${new Date(link.syncedAt).toLocaleString()}` : "Not synced yet"}</small>
            {!phone && <small>Not your phone? Remove it: whoever scans the code first is paired.</small>}
          </p>
          <button className="btn quiet" onClick={() => actions.removeDevice(d.key)}>Remove</button>
        </div>
      ))}
      {!phone && !link.offer && (
        <div className="row">
          <button className="btn" disabled={link.busy} onClick={() => actions.startPairing()}>
            {link.devices.length ? "Pair a different phone" : "Pair a phone"}
          </button>
        </div>
      )}
      {!phone && link.offer && (
        <>
          <p>In Lastgig on your phone, open Setup and scan this. It works once, for two minutes.</p>
          <img className="qr" alt="Pairing code" src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(link.offer.svg)}`} />
          <p className="sub">No camera? Paste this on the phone. Treat it like a password.</p>
          <textarea className="code" readOnly rows={4} aria-label="Pairing text" value={link.offer.text} onFocus={(e) => e.target.select()} />
          <div className="row"><button className="btn quiet" onClick={() => actions.cancelPairing()}>Close</button></div>
        </>
      )}
      {phone && link.devices.length === 0 && (
        <>
          <div className="row"><button className="btn" disabled={link.busy} onClick={() => actions.scan()}>Scan the code on the PC</button></div>
          <form className="row" onSubmit={(e) => { e.preventDefault(); actions.pairWith(typed); setTyped(""); }}>
            <textarea className="code" rows={3} aria-label="Pairing text from the PC" placeholder="Or paste the pairing text here" value={typed} onChange={(e) => setTyped(e.target.value)} />
            <button className="btn quiet" disabled={link.busy || !typed.trim()}>Pair</button>
          </form>
        </>
      )}
      {link.message && <p className="msg" role="status">{link.message}</p>}
      {link.scanning && createPortal(
        <div className="scanner">
          <span>Point the camera at the code on your {other}</span>
          <button className="btn" onClick={() => actions.cancelScan()}>Cancel</button>
        </div>,
        document.body,
      )}
    </section>
  );
}
