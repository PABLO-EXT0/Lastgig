import { useMemo, useRef } from "react";
import { useData } from "../data/context";
import { checkWords, DASH, gb1 } from "../data/derive";
import type { AppInfo } from "../data/types";
import { checkLayout, dots, HOME, NET, night } from "../house/art";
import { useFrame, useSize } from "../house/hooks";

export function Check({ wide, pause }: { wide: boolean; pause: (a: AppInfo) => void }) {
  const [s, data] = useData();
  const art = useRef<HTMLDivElement>(null);
  const moving = useRef<SVGGElement>(null);
  const [w, h] = useSize(art);
  const layout = useMemo(() => (w && h ? checkLayout(w, h, wide) : null), [w, h, wide]);
  const check = s.check;

  const local = !s.reading ? null : check.phase === "idle" ? 0 : check.localGb;
  const leak = !s.reading ? null : check.phase === "idle" ? 0 : check.phase === "done" ? (check.leakGb ?? check.leaks.reduce((sum, l) => sum + l.gb, 0)) : check.leakGb;

  useFrame((t) => {
    if (!layout || !moving.current) return;
    const running = !!s.reading && check.phase === "run";
    moving.current.innerHTML = dots(
      [
        { pts: layout.local, r: running && check.localGb > 0 ? 6 : 0, c: HOME },
        { pts: layout.leak, r: running && check.leakGb > 0 ? 3 : 0, c: NET },
      ],
      t,
    );
  });

  const [title, body] = checkWords(s);
  const leaking = check.phase === "done" ? s.apps.find((a) => a.id === check.leaks[0]?.appId) : undefined;

  return (
    <div className="ck">
      <div className="art" ref={art}>
        <svg aria-hidden="true">
          <g dangerouslySetInnerHTML={{ __html: (wide ? layout?.svg : layout && night(layout.svg)) ?? "" }} />
          <g ref={moving} />
        </svg>
        {layout && (
          <>
            <div className="tag home" style={{ left: layout.tags.local[0], top: layout.tags.local[1] }}>
              <b>{local === null ? DASH : gb1(local)} GB</b>at home
            </div>
            <div className="tag out" style={{ left: layout.tags.leak[0], top: layout.tags.leak[1] }}>
              <b>{leak === null ? DASH : gb1(leak)}</b>{wide ? "GB counted" : "counted"}
            </div>
          </>
        )}
      </div>
      <div className="say">
        <div role="status">
          <h2>{title}</h2>
          <p>{body}</p>
        </div>
        <div className="row">
          {s.reading && check.phase === "idle" && !(s.link && !s.link.devices.length) && <button className="btn big" onClick={() => data.startCheck()}>Start the check</button>}
          {check.phase === "run" && (
            <>
              <button className="btn big" onClick={() => data.stopCheck()}>It arrived</button>
              <button className="btn quiet big" onClick={() => data.resetCheck()}>Cancel</button>
            </>
          )}
          {check.phase === "waiting" && (
            <>
              <button className="btn quiet big" onClick={() => data.stopCheck(true)}>Show what there is</button>
              <button className="btn quiet big" onClick={() => data.resetCheck()}>Cancel</button>
            </>
          )}
          {check.phase === "done" && (
            <>
              {leaking && !leaking.paused && !leaking.pending && leaking.pausable !== false && s.canPause && <button className="btn big" onClick={() => pause(leaking)}>Pause {leaking.name}</button>}
              <button className="btn quiet big" onClick={() => data.resetCheck()}>Check again</button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
