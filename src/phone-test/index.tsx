import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { formatReport, runTest, type Download, type Phone, type Snapshot } from "./report";
import "./phone-test.css";

const PLUGIN = "plugin:lastgig-android|";

const phone: Phone = {
  snapshot: (since) => invoke<Snapshot>(`${PLUGIN}snapshot`, { since }),
  download: (bytes) => invoke<Download>(`${PLUGIN}download_test_file`, { bytes }),
};

const clock = {
  now: () => Date.now(),
  sleep: (ms: number) => new Promise<void>((done) => setTimeout(done, ms)),
};

interface Access {
  granted: boolean;
  device: string;
}

/** The phone usage test. Shows nothing anywhere but on Android. */
export function PhoneTest() {
  return /Android/i.test(navigator.userAgent) ? <Screen /> : null;
}

function Screen() {
  const [access, setAccess] = useState<Access | null>(null);
  const [status, setStatus] = useState("");
  const [report, setReport] = useState("");
  const [running, setRunning] = useState(false);
  const stop = useRef(false);

  const check = useCallback(async () => {
    try {
      setAccess(await invoke<Access>(`${PLUGIN}usage_access`));
    } catch (error) {
      setStatus(String(error));
    }
  }, []);

  // The user grants access in Settings, so look again on the way back.
  useEffect(() => {
    void check();
    document.addEventListener("visibilitychange", check);
    return () => document.removeEventListener("visibilitychange", check);
  }, [check]);

  async function grant() {
    try {
      await invoke(`${PLUGIN}open_usage_access`);
    } catch (error) {
      setStatus(String(error));
    }
  }

  async function start(bytes: number) {
    stop.current = false;
    setRunning(true);
    setReport("");
    try {
      const result = await runTest(phone, clock, bytes, setStatus, () => stop.current);
      setReport(formatReport(result, access?.device ?? "unknown"));
      setStatus(result.delayMs === null ? "Finished without the whole file in the totals." : "Finished.");
    } catch (error) {
      setStatus(`The test failed: ${String(error)}`);
    } finally {
      setRunning(false);
    }
  }

  async function copy() {
    try {
      await invoke(`${PLUGIN}copy_text`, { text: report });
      setStatus("Copied.");
    } catch (error) {
      setStatus(String(error));
    }
  }

  return (
    <section className="phone-test">
      <h1>Phone usage test</h1>
      <p>
        Usage access: <strong>{access === null ? "checking…" : access.granted ? "granted" : "not granted"}</strong>
      </p>
      <button onClick={grant} disabled={running}>
        Grant access
      </button>
      <p>The test uses that much of your plan if you are on mobile data.</p>
      <button onClick={() => start(10_000_000)} disabled={running || !access?.granted}>
        Start test (10 MB)
      </button>
      <button onClick={() => start(50_000_000)} disabled={running || !access?.granted}>
        Start test (50 MB)
      </button>
      {running && <button onClick={() => (stop.current = true)}>Stop waiting and show result</button>}
      <p role="status">{status}</p>
      {report && (
        <>
          <button onClick={copy}>Copy result</button>
          <pre>{report}</pre>
        </>
      )}
    </section>
  );
}
