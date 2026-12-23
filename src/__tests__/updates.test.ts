import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test, vi } from "vitest";
import { installUpdate, lookForUpdate } from "../data/updates";
import { Updates } from "../ui/Updates";

const update = () => ({ version: "9.0.0", downloadAndInstall: vi.fn(async () => {}) });
const no = async () => false;

test("finding an update does not install it", async () => {
  const found = update();
  expect((await lookForUpdate(async () => found, no)).step).toBe("found");
  expect(found.downloadAndInstall).not.toHaveBeenCalled();
  expect((await installUpdate(found)).step).toBe("installed");
  expect(found.downloadAndInstall).toHaveBeenCalledOnce();
});

test("nothing newer, a .deb copy and failures are told apart", async () => {
  expect((await lookForUpdate(async () => null, no)).step).toBe("newest");
  expect((await lookForUpdate(async () => update(), async () => true)).step).toBe("by-hand");
  const down = async () => Promise.reject(new Error("offline"));
  expect((await lookForUpdate(down, no)).step).toBe("failed");
  expect((await installUpdate({ version: "9.0.0", downloadAndInstall: down })).step).toBe("failed");
});

test("the card is there on the phone too", () => {
  vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Linux; Android 16)" });
  expect(renderToStaticMarkup(createElement(Updates))).toContain("Check for updates");
  vi.unstubAllGlobals();
});

test("the phone asks the app, and downloads only when told to", async () => {
  vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Linux; Android 16)" });
  const answers: Record<string, unknown> = { update_check: "9.0.0", update_install: "allow" };
  const invoke = vi.fn(async (command: string) => answers[command]);
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
  const found = await lookForUpdate();
  if (found.step !== "found") throw new Error(found.step);
  expect(invoke.mock.calls.map((c) => c[0])).toEqual(["update_check"]);
  expect((await installUpdate(found.update)).step).toBe("allow");
  answers.update_install = "installer";
  expect((await installUpdate(found.update)).step).toBe("installer");
  invoke.mockRejectedValueOnce("The download doesn’t carry Lastgig’s signature.");
  expect(await installUpdate(found.update)).toEqual({ step: "failed", message: "The update wasn’t installed. The download doesn’t carry Lastgig’s signature." });
  answers.update_check = null;
  expect((await lookForUpdate()).step).toBe("newest");
  vi.unstubAllGlobals();
});
