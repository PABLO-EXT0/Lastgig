import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import { HelperCard, HelperPrompt, HelperSetup, type Outcome, type Seen } from "../ui/HelperSetup";

const nothing = () => {};
const prompt = (seen: Seen, outcome: Outcome | null = null, busy = false) =>
  renderToStaticMarkup(createElement(HelperPrompt, { seen, outcome, busy, act: nothing, later: nothing }));
const card = (seen: Seen) =>
  renderToStaticMarkup(createElement(HelperCard, { seen, outcome: null, busy: false, act: nothing }));

test("asks to install or update, and only then", () => {
  expect(prompt({ state: "missing", removable: false })).toContain("Install helper");
  expect(prompt({ state: "outdated", removable: true })).toContain("Update helper");
  expect(prompt({ state: "ok", removable: true })).toBe("");
  expect(prompt({ state: "unavailable", removable: false })).toBe("");
});

test("shows what to type when the password prompt can't", () => {
  const html = prompt(
    { state: "missing", removable: false },
    { result: "no-prompt", message: "Paste this", command: "sudo sh -c x" },
  );
  expect(html).toContain("Paste this");
  expect(html).toContain("sudo sh -c x");
  expect(prompt({ state: "missing", removable: false }, null, true)).toContain("Waiting for your password");
});

test("the card removes what is installed, and is not there otherwise", () => {
  expect(card({ state: "ok", removable: true })).toContain("Remove helper");
  expect(card({ state: "ok", removable: false })).toBe("");
  expect(card({ state: "missing", removable: false })).not.toContain("Remove helper");
  expect(renderToStaticMarkup(createElement(HelperSetup, { setup: true }))).toBe("");
});
