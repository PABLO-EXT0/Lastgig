import { expect, test } from "vitest";
import { App } from "../App";

test("the app has a root component", () => {
  expect(typeof App).toBe("function");
});
