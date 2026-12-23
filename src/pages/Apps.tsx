import { useData } from "../data/context";
import { appStatus, deviceGb, gb1, pauseWords, SMALL_GB, sizeText } from "../data/derive";
import type { AppInfo } from "../data/types";
import { door } from "../house/art";
import type { Room } from "./Home";

const ROOMS: [Room, string][] = [["pc", "PC"], ["phone", "Phone"], ["other", "The rest"]];
export const REST = "This is your provider’s number minus what the PC and phone counted. TVs, consoles, guests and other phones land here. No app on your PC or phone can see which one it was.";

export const BYPASS = "A paused app can still reach programs on the same device, and the home network. A VPN or proxy app there can carry it online: pause that app too, or it bypasses the pause.";

export function Apps({ room, setRoom, pause }: { room: Room; setRoom: (r: Room) => void; pause: (a: AppInfo) => void }) {
  const [s, data] = useData();
  const max = Math.max(0, ...Object.values(s.reading?.apps ?? {}).map((u) => u.monthGb));
  const used = (a: AppInfo) => s.reading?.apps[a.id]?.monthGb ?? 0;
  // Most used first. The small ones are listed below the doors, each still pausable.
  const own = s.apps.filter((a) => a.device === room).sort((a, b) => used(b) - used(a) || a.name.localeCompare(b.name));
  const big = own.filter((a) => used(a) >= SMALL_GB);
  const small = own.filter((a) => used(a) < SMALL_GB);
  const words = (a: AppInfo) => (
    <div>
      <b>{a.name}</b>
      <small>{appStatus(s, a)}</small>
      {(a.note || a.paused) && <small>{a.note ?? pauseWords(a)}</small>}
    </div>
  );
  /* A pause that did not happen can always be called off. */
  const toggle = (a: AppInfo) =>
    s.features.acts && (a.pausable !== false || a.pending) && (
      <button className={a.paused || a.pending ? "btn quiet" : "btn"} disabled={!s.canPause && !a.pending} onClick={() => (a.paused || a.pending ? data.setPaused(a.id, false) : pause(a))}>
        {a.paused || a.pending ? "Open door" : "Shut door"}
      </button>
    );
  return (
    <div className="page">
      <h2>Doors to the internet</h2>
      <div className="filter" role="group" aria-label="Device">
        {ROOMS.map(([key, label]) => (
          <button key={key} aria-pressed={room === key} onClick={() => setRoom(key)}>
            {label} <b>{gb1(deviceGb(s, key))} GB</b>
          </button>
        ))}
      </div>
      {s.measuring !== "live" && (
        <p className="notice" role="status">
          {s.measuring === "stopped" ? `Not measuring, so there are no numbers to show. ${s.stopped ?? ""}` : "No numbers yet. Nothing has been measured."}
        </p>
      )}
      {room === "other" ? (
        <div className="card below">
          <h3>{gb1(s.reading?.otherGb)} GB from other devices</h3>
          <p>{REST}</p>
        </div>
      ) : (
        <>
          {!own.length && <p className="notice">No apps counted here yet.</p>}
          {s.link && room !== s.link.role
            ? <p className="notice">Lastgig on the {room === "pc" ? "PC" : "phone"} pauses these, and shows which doors are shut.</p>
            : s.pauseNote && <p className="notice">{s.pauseNote}</p>}
          {s.features.acts && <p className="notice">{BYPASS}</p>}
          {s.apps.some((a) => a.device === room && (a.paused || a.pending) && a.pausable !== false) && (
            <div className="row"><button className="btn quiet" onClick={() => data.resumeAll()}>Open all doors</button></div>
          )}
          {big.length > 0 && (
            <div className="doors">
              {big.map((a) => (
                <div key={a.id} className={a.paused ? "dr off" : "dr"} data-app={a.id}>
                  <svg viewBox="0 0 200 118" preserveAspectRatio="xMidYMax slice" aria-hidden="true" dangerouslySetInnerHTML={{ __html: door(max ? used(a) / max : 0, a.paused) }} />
                  {words(a)}
                  {toggle(a)}
                </div>
              ))}
            </div>
          )}
          {small.length > 0 && (
            <details className="card below small-apps" key={room} open>
              <summary>
                {small.length} {big.length ? "smaller " : "small "}app{small.length > 1 ? "s" : ""}
                {s.reading && small.some((a) => s.reading?.apps[a.id]) ? `, ${sizeText(small.reduce((sum, a) => sum + used(a), 0))} together` : ""}
              </summary>
              <ul>
                {small.map((a) => (
                  <li key={a.id} className="line" data-app={a.id}>
                    {words(a)}
                    {toggle(a)}
                  </li>
                ))}
              </ul>
            </details>
          )}
          {s.reading && (
            <div className="card below">
              <p><b>Files between PC and phone: {gb1(s.reading.localGb)} GB, free.</b> It moved from room to room and never went through a door.</p>
            </div>
          )}
        </>
      )}
    </div>
  );
}
