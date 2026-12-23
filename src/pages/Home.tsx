import { useMemo, useRef } from "react";
import { useData } from "../data/context";
import { DASH, deviceGb, deviceRate, gb1, meterWords } from "../data/derive";
import type { Device } from "../data/types";
import { dots, HOME, homeLayout, NET, type Point } from "../house/art";
import { useFrame, useSize } from "../house/hooks";

export type Room = Device | "other";

function Digits({ value }: { value: number | null }) {
  const text = value === null ? "–––.–" : Math.max(0, value).toFixed(1).padStart(5, "0");
  return (
    <div className="dg" role="img" aria-label={value === null ? "No reading" : `${gb1(value)} GB left`}>
      {[...text].map((c, i) => (c === "." ? <em key={i} /> : <s key={i} className={i === text.length - 1 ? "r" : ""}>{c}</s>))}
    </div>
  );
}

export function Home({ wide, openRoom }: { wide: boolean; openRoom: (room: Room) => void }) {
  const [s] = useData();
  const host = useRef<HTMLDivElement>(null);
  const meter = useRef<HTMLDivElement>(null);
  const moving = useRef<SVGGElement>(null);
  const disc = useRef<HTMLElement>(null);
  const spin = useRef(0);
  const [w, h] = useSize(host);
  const [, meterHeight] = useSize(meter);

  // A phone on its side has little height: the meter moves up and gets smaller,
  // so it stays clear of the key below it.
  const short = wide && h < 460;
  const meterTop = !wide ? 4 : short ? 8 : Math.max(96, h * 0.2);
  const lit = (d: Device) => {
    const own = s.apps.filter((a) => a.device === d);
    return own.length === 0 || own.some((a) => !a.paused);
  };
  const pcOn = lit("pc");
  const phoneOn = lit("phone");
  const layout = useMemo(
    () => (w && h ? homeLayout({ w, h, wide, meterTop, meterHeight, pcOn, phoneOn }) : null),
    [w, h, wide, meterTop, meterHeight, pcOn, phoneOn],
  );

  useFrame((t, dt) => {
    if (!layout || !moving.current || !disc.current) return;
    const reading = s.reading;
    if (!reading) {
      moving.current.innerHTML = "";
      return;
    }
    const pc = deviceRate(s, "pc");
    const phone = deviceRate(s, "phone");
    const all = pc + phone + 0.05;
    const up = reading.uploading;
    const flip = (pts: Point[]) => [...pts].reverse();
    moving.current.innerHTML = dots(
      [
        { pts: layout.pc, r: pc, c: NET },
        { pts: up ? flip(layout.phone) : layout.phone, r: phone, c: NET },
        { pts: up ? layout.toMeter : flip(layout.toMeter), r: all, c: NET },
        ...(reading.localRateMBs > 0 ? [{ pts: flip(layout.pc).concat(layout.phone), r: 4, c: HOME }] : []),
      ],
      t,
    );
    spin.current = (spin.current + dt * (20 + all * 26)) % 260;
    disc.current.style.left = `${spin.current - 20}px`;
  });

  const [head, detail] = meterWords(s);
  const room = (key: Room, label: string) => {
    if (!layout) return null;
    const gb = deviceGb(s, key);
    const [x, y] = layout.labels[key];
    return (
      <button className="room" style={{ left: x, top: y }} onClick={() => openRoom(key)}>
        <b>{label}</b> {gb === null ? DASH : gb1(gb)} GB
      </button>
    );
  };

  return (
    <div className={short ? "hs short" : "hs"} ref={host}>
      <svg aria-hidden="true">
        <g dangerouslySetInnerHTML={{ __html: layout?.svg ?? "" }} />
        <g ref={moving} />
      </svg>
      <div className="meter" ref={meter} style={wide ? { left: w - 258, top: meterTop } : undefined}>
        <Digits value={s.reading?.leftGb ?? null} />
        <div className="disc"><i ref={disc} hidden={!s.reading} /></div>
        <p><b>{head}</b></p>
        <p>{detail}</p>
        {s.reading?.note && <p>{s.reading.note}</p>}
      </div>
      {room("phone", "Phone")}
      {room("pc", "PC")}
      {room("other", "The rest")}
      <div className="key">
        <span><i style={{ background: HOME }} />Stays home, free</span>
        <span><i style={{ background: NET }} />Uses internet</span>
      </div>
    </div>
  );
}
