import { useData } from "../data/context";
import { appStatus, deviceGb, gb1, pauseWords } from "../data/derive";
import type { AppInfo } from "../data/types";
import { door, night } from "../house/art";
import type { Room } from "./Home";

const ROOMS: [Room, string][] = [["pc", "PC"], ["phone", "Phone"], ["other", "The rest"]];
export const REST = "This is your provider’s number minus what the PC and phone counted. TVs, consoles, guests and other phones land here. No app on your PC or phone can see which one it was.";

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
          {s.measuring === "stopped" ? "Not measuring. Every pause is lifted and there are no numbers to show." : "No numbers yet. Nothing has been measured."}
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
          {!s.features.acts && <p className="notice">Pausing apps isn’t ready yet.</p>}
          <div className="doors">
            {s.apps.filter((a) => a.device === room).map((a) => {
              const used = s.reading?.apps[a.id]?.monthGb ?? 0;
              return (
                <div key={a.id} className={a.paused ? "dr off" : "dr"}>
                  <svg viewBox="0 0 200 118" preserveAspectRatio="xMidYMax slice" aria-hidden="true" dangerouslySetInnerHTML={{ __html: paint(max ? used / max : 0, a.paused) }} />
                  <div>
                    <b>{a.name}</b>
                    <small>{appStatus(s, a)}</small>
                    {a.paused && <small>{pauseWords(a)}</small>}
                  </div>
                  {!a.group && s.features.acts && (
                    <button className={a.paused ? "btn quiet" : "btn"} disabled={!s.canPause} onClick={() => (a.paused ? data.setPaused(a.id, false) : pause(a))}>
                      {a.paused ? "Open door" : "Shut door"}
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
