import { useEffect, useRef, type ReactNode } from "react";
import type { AppInfo } from "../data/types";

function Sheet({ title, no, children }: { title: string; no: () => void; children: ReactNode }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = box.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return (
    <dialog className="sheet" ref={box} aria-labelledby="sheet-title" onCancel={(e) => { e.preventDefault(); no(); }}>
      <h3 id="sheet-title">{title}</h3>
      {children}
    </dialog>
  );
}

/** Asked once, before the first phone app is paused. */
export function VpnSheet({ app, yes, no }: { app: AppInfo; yes: () => void; no: () => void }) {
  return (
    <Sheet title={`Pause ${app.name} on the phone?`} no={no}>
      <p>Android only lets one app do this at a time, through its VPN slot. Lastgig would take that slot. Nothing leaves your phone, but another VPN can’t run while it’s on.</p>
      <div className="row">
        <button className="btn" onClick={yes}>Turn on and pause</button>
        <button className="btn quiet" onClick={no}>Not now</button>
      </div>
    </Sheet>
  );
}

/** Another VPN is on right now. Nothing happens without a tap here. */
export function OtherVpnSheet({ yes, no }: { yes: () => void; no: () => void }) {
  return (
    <Sheet title="Your other VPN will disconnect" no={no}>
      <p>A VPN is on now. Android runs one at a time, so pausing disconnects it, and your traffic stops going through it until you turn it on again.</p>
      <div className="row">
        <button className="btn" onClick={yes}>Disconnect it and pause</button>
        <button className="btn quiet" onClick={no}>Keep my VPN</button>
      </div>
    </Sheet>
  );
}
