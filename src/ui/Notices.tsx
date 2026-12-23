import { useData } from "../data/context";

/** Warnings and problems that need reading or answering. */
export function Notices() {
  const [s, data] = useData();
  if (!s.notices?.length) return null;
  return (
    <div className="alerts" role="status">
      {s.notices.map((n) => (
        <div key={n.id}>
          <p>{n.text}</p>
          <span className="row">
            {n.actions.map((a, i) => (
              <button key={a.act} className={i ? "btn quiet" : "btn"} onClick={() => data.act(n.id, a.act)}>{a.label}</button>
            ))}
          </span>
        </div>
      ))}
    </div>
  );
}
