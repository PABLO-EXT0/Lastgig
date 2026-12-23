import { useState } from "react";
import { installUpdate, lookForUpdate, type UpdateState } from "../data/updates";

function words(state: UpdateState) {
  switch (state.step) {
    case "idle": return "Lastgig only looks when you ask";
    case "checking": return "Checking…";
    case "newest": return "You have the newest version";
    case "found": return `Version ${state.update.version} is ready. Lastgig may close while it installs`;
    case "allow": return "Allow Lastgig to install apps on the page that opened, come back, then press Install";
    case "installer": return `Android asks you to confirm version ${state.update.version}. If you close that, press Install again`;
    case "installing": return `Installing version ${state.update.version}…`;
    case "installed": return "Installed. Restart Lastgig to use it";
    case "by-hand": return `Version ${state.version} is out. This copy came from the .deb, so get the new one from the releases page`;
    case "failed": return state.message;
  }
}

export function Updates() {
  const [state, setState] = useState<UpdateState>({ step: "idle" });
  const busy = state.step === "checking" || state.step === "installing";

  return (
    <section className="card">
      <h3>Updates</h3>
      <div className="line">
        <p role="status"><small>{words(state)}</small></p>
        {state.step === "found" || state.step === "allow" || state.step === "installer" ? (
          <span className="row">
            <button className="btn" onClick={() => { setState({ step: "installing", update: state.update }); void installUpdate(state.update).then(setState); }}>Install</button>
            <button className="btn quiet" onClick={() => setState({ step: "idle" })}>Not now</button>
          </span>
        ) : (
          <button className="btn quiet" disabled={busy} onClick={() => { setState({ step: "checking" }); void lookForUpdate().then(setState); }}>Check for updates</button>
        )}
      </div>
    </section>
  );
}
