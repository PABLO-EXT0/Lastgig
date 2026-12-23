import { useData } from "../data/context";
import { appStatus, deviceGb, gb1, pauseWords } from "../data/derive";
import type { AppInfo } from "../data/types";
import { door, night } from "../house/art";
import type { Room } from "./Home";

const ROOMS: [Room, string][] = [["pc", "PC"], ["phone", "Phone"], ["other", "The rest"]];
export const REST = "This is your provider’s number minus what the PC and phone counted. TVs, consoles, guests and other phones land here. No app on your PC or phone can see which one it was.";

export const BYPASS = "A paused app can still reach programs on the same device, and the home network. A VPN or proxy app there can carry it online: pause that app too, or it bypasses the pause.";

export function Apps({ wide, room, setRoom, pause }: { wide: boolean; room: Room; setRoom: (r: Room) => void; pause: (a: AppInfo) => void }) {
  const [s, data] = useData();
  const paint = wide ? door : (share: number, shut: boolean) => night(door(share, shut));
  const max = Math.max(0, ...Object.values(s.reading?.apps ?? {}).map((u) => u.monthGb));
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
          {!s.apps.some((a) => a.device === room) && <p className="notice">No apps counted here yet.</p>}
          {s.link && room !== s.link.role
            ? <p className="notice">Lastgig on the {room === "pc" ? "PC" : "phone"} pauses these, and shows which doors are shut.</p>
            : s.pauseNote && <p className="notice">{s.pauseNote}</p>}
          {s.features.acts && <p className="notice">{BYPASS}</p>}
          {s.apps.some((a) => a.device === room && (a.paused || a.pending) && a.pausable !== false) && (
            <div className="row"><button className="btn quiet" onClick={() => data.resumeAll()}>Open all doors</button></div>
          )}
          <div className="doors">
            {s.apps.filter((a) => a.device === room).map((a) => {
              const used = s.reading?.apps[a.id]?.monthGb ?? 0;
              return (
                <div key={a.id} className={a.paused ? "dr off" : "dr"} data-app={a.id}>
                  <svg viewBox="0 0 200 118" preserveAspectRatio="xMidYMax slice" aria-hidden="true" dangerouslySetInnerHTML={{ __html: paint(max ? used / max : 0, a.paused) }} />
                  <div>
                    <b>{a.name}</b>
                    <small>{appStatus(s, a)}</small>
                    {(a.note || a.paused) && <small>{a.note ?? pauseWords(a)}</small>}
                  </div>
                  {/* A pause that did not happen can always be called off. */}
                  {!a.group && s.features.acts && (a.pausable !== false || a.pending) && (
                    <button className={a.paused || a.pending ? "btn quiet" : "btn"} disabled={!s.canPause && !a.pending} onClick={() => (a.paused || a.pending ? data.setPaused(a.id, false) : pause(a))}>
                      {a.paused || a.pending ? "Open door" : "Shut door"}
                    </button>
                  )}
                </div>
              );
            })}
          </div>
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
