// The app's own update, for computers. Nothing here runs until the user asks.
import { getBundleType } from "@tauri-apps/api/app";
import { check } from "@tauri-apps/plugin-updater";

export interface Found {
  version: string;
  downloadAndInstall(): Promise<void>;
}

export type UpdateState =
  | { step: "idle" | "checking" | "newest" | "installed" }
  | { step: "found" | "installing"; update: Found }
  /** A .deb copy: the feed only carries the AppImage, which can't replace it. */
  | { step: "by-hand"; version: string }
  | { step: "failed"; message: string };

// No options that change what counts as an update: only a newer version does.
const ask = (): Promise<Found | null> => check({ timeout: 30_000 });
const isDeb = async () => (await getBundleType().catch(() => null)) === "deb";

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
    await update.downloadAndInstall();
    return { step: "installed" };
  } catch {
    return { step: "failed", message: "The update wasn’t installed." };
  }
}
