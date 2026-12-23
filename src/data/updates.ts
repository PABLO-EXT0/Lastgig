// The app's own update. Nothing here runs until the user asks.
import { getBundleType } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { check } from "@tauri-apps/plugin-updater";

/** How a phone's install ends: Android's installer is open, or it needs allowing first. */
export type Handoff = "installer" | "allow";

export interface Found {
  version: string;
  downloadAndInstall(): Promise<Handoff | void>;
}

export type UpdateState =
  | { step: "idle" | "checking" | "newest" | "installed" }
  | { step: "found" | "installing" | Handoff; update: Found }
  /** A .deb copy: the feed only carries the AppImage, which can't replace it. */
  | { step: "by-hand"; version: string }
  | { step: "failed"; message: string };

const isPhone = () => /Android/i.test(navigator.userAgent);
// Android has no Tauri updater; the app's own commands check the same feed.
const askPhone = async (): Promise<Found | null> => {
  const version = await invoke<string | null>("update_check");
  return version === null ? null : { version, downloadAndInstall: () => invoke<Handoff>("update_install") };
};
// No options that change what counts as an update: only a newer version does.
const ask = (): Promise<Found | null> => (isPhone() ? askPhone() : check({ timeout: 30_000 }));
const isDeb = async () => !isPhone() && (await getBundleType().catch(() => null)) === "deb";

export async function lookForUpdate(find = ask, deb = isDeb): Promise<UpdateState> {
  try {
    const update = await find();
    if (!update) return { step: "newest" };
    return (await deb()) ? { step: "by-hand", version: update.version } : { step: "found", update };
  } catch {
    return { step: "failed", message: "Couldn’t check for updates. Try again later." };
  }
}

/** Only for the button that confirms the install. */
export async function installUpdate(update: Found): Promise<UpdateState> {
  try {
    const handoff = await update.downloadAndInstall();
    return handoff ? { step: handoff, update } : { step: "installed" };
  } catch (e) {
    // The app's own commands say why, in words meant for the screen.
    const why = typeof e === "string" ? ` ${e}` : "";
    return { step: "failed", message: `The update wasn’t installed.${why}` };
  }
}
