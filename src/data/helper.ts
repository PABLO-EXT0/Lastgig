/** What to say when the PC helper is missing or unwell, and how to fix it. */
import type { HelperHelp } from "./types";

/** As the app reports it. */
export interface Helper {
  connected: boolean;
  problem: "absent" | "refused" | "lost" | null;
  error: string | null;
  measure_error: string | null;
  pause_error: string | null;
  paused: string[];
  not_paused: [app: string, reason: string][];
}

/** The commands that build and install the helper for this copy of the app. */
export function installCommands(system: string, appPath: string): string[] {
  if (system === "windows") {
    // Only a file under Program Files can be checked by the helper.
    const app = /\\Program Files( \(x86\))?\\/i.test(appPath) && !appPath.includes('"') ? `--app "${appPath}"` : "--any-app";
    return [
      "cargo build --release -p lastgig-helper-windows --bin lastgig-helper",
      `.\\target\\release\\lastgig-helper.exe install ${app}`,
    ];
  }
  // The same for a file only the system can change; an AppImage is not one.
  const app = /^\/usr\/[\w./-]+$/.test(appPath) ? `--app "${appPath}"` : "--any-app";
  return [
    "cargo build --release -p lastgig-helper-linux --bin lastgig-helper",
    `sudo ./target/release/lastgig-helper install ${app}`,
  ];
}

const build = (system: string) =>
  `The Lastgig packages don’t include it yet. Build it from the Lastgig source (needs Rust${system === "windows" ? "" : " and clang"}), then install it once${system === "windows" ? " from a terminal run as administrator" : ""}:`;

export function helperHelp(h: Helper, system: string, appPath: string): HelperHelp | undefined {
  const commands = installCommands(system, appPath);
  if (h.connected) {
    if (h.measure_error) return { title: "The helper can’t measure", text: h.measure_error, commands: [] };
    if (h.pause_error) return { title: "The helper can’t pause apps", text: `It measures, but nothing can be paused: ${h.pause_error}`, commands: [] };
    return undefined;
  }
  if (h.problem === "refused")
    return { title: "The helper won’t talk to this copy of Lastgig", text: `It was installed for another copy or another user. ${build(system)}`, commands };
  if (h.problem === "lost")
    return {
      title: "The helper stopped answering",
      text: `Lastgig keeps trying. If it doesn’t come back, restart it:${h.error ? ` (${h.error})` : ""}`,
      commands: system === "windows" ? ["sc.exe start lastgig-helper"] : ["sudo systemctl restart lastgig-helper"],
    };
  return {
    title: "The measuring helper isn’t running",
    text: `Without it Lastgig can’t count or pause anything on this PC. ${build(system)}`,
    commands,
  };
}

/** Why the meter is not running on the PC. */
export function notStarted(h: Helper | null | undefined): string {
  if (!h) return "Measuring is not running, so there is no number to show.";
  if (h.connected) return "The helper is running but can’t measure. Setup says why.";
  if (h.problem === "refused") return "The helper won’t talk to this copy of Lastgig. See Setup.";
  if (h.problem === "lost") return "The helper stopped answering. Lastgig keeps trying.";
  return "The measuring helper isn’t running. Setup says how to install it.";
}
