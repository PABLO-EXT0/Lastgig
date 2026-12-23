import { useEffect, useRef } from "react";
import type { AppInfo } from "../data/types";

/** Asked once, before the first phone app is paused. */
export function VpnSheet({ app, yes, no }: { app: AppInfo; yes: () => void; no: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = box.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return (
    <dialog className="sheet" ref={box} aria-labelledby="sheet-title" onCancel={(e) => { e.preventDefault(); no(); }}>
      <h3 id="sheet-title">Pause {app.name} on the phone?</h3>
      <p>Android only lets one app do this at a time, through its VPN slot. Lastgig would take that slot. Nothing leaves your phone, but another VPN can’t run while it’s on.</p>
      <div className="row">
        <button className="btn" onClick={yes}>Turn on and pause</button>
        <button className="btn quiet" onClick={no}>Not now</button>
      </div>
    </dialog>
  );
}
