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

interface Fix {
  how: string;
  commands: string[];
}

/** How to install the helper for this copy of the app, as the release packages it. */
export function helperInstall(system: string, appPath: string): Fix {
  if (system === "windows") {
    // Only a file under Program Files can be checked by the helper. The
    // installer puts the app there, with the helper beside it.
    if (/\\Program Files( \(x86\))?\\/i.test(appPath) && !/["$`]/.test(appPath)) {
      const helper = appPath.replace(/[^\\]+$/, "lastgig-helper-win.exe");
      return {
        how: "The installer sets it up. To put it back, run this in PowerShell opened as administrator:",
        commands: [`& "${helper}" install --app "${appPath}"`],
      };
    }
    return {
      how: "This copy came without it. Use the Lastgig installer, or build it from the source (needs Rust) and run the second line as administrator:",
      commands: ["cargo build --release -p lastgig-helper-windows --bin lastgig-helper-win", ".\\target\\release\\lastgig-helper-win.exe install --any-app"],
    };
  }
  if (appPath === "/usr/bin/lastgig")
    return {
      how: "The .deb package sets it up. To put it back, run:",
      commands: ["sudo /usr/lib/lastgig-helper/lastgig-helper install --app /usr/bin/lastgig"],
    };
  if (appPath.includes("/.mount_"))
    return {
      how: "For the AppImage it is a separate download. Get lastgig-helper-…-linux-x86_64.tar.gz from the releases page, then run:",
      commands: ["tar -xzf lastgig-helper-*-linux-x86_64.tar.gz", "./lastgig-helper-*/install.sh"],
    };
  return {
    how: "This copy came without it. Build it from the source (needs Rust and clang), then run:",
    commands: ["cargo build --release -p lastgig-helper-linux --bin lastgig-helper", "sudo ./target/release/lastgig-helper install --any-app"],
  };
}

export function helperHelp(h: Helper, system: string, appPath: string): HelperHelp | undefined {
  const { how, commands } = helperInstall(system, appPath);
  if (h.connected) {
    if (h.measure_error) return { title: "The helper can’t measure", text: h.measure_error, commands: [] };
    if (h.pause_error) return { title: "The helper can’t pause apps", text: `It measures, but nothing can be paused: ${h.pause_error}`, commands: [] };
    return undefined;
  }
  if (h.problem === "refused")
    return { title: "The helper won’t talk to this copy of Lastgig", text: `It was installed for another copy or another user. ${how}`, commands };
  if (h.problem === "lost")
    return {
      title: "The helper stopped answering",
      text: `Lastgig keeps trying.${h.error ? ` (${h.error})` : ""} If it doesn’t come back, restart it:`,
      commands: system === "windows" ? ["sc.exe start LastgigHelper"] : ["sudo systemctl restart lastgig-helper"],
    };
  return {
    title: "The measuring helper isn’t running",
    text: `Without it Lastgig can’t count or pause anything on this PC. ${how}`,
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
