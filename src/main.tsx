import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/fredoka/wght.css";
import "@fontsource/saira-condensed/latin-600.css";
import "@fontsource/saira-condensed/latin-700.css";
import { App } from "./App";
import { isTauri } from "@tauri-apps/api/core";
import { createSampleData, SCENARIOS } from "./data/sample";
import { createAppData } from "./data/tauri";
import { TABS } from "./ui/icons";
import "./app.css";

// In a plain browser there is no core, so the numbers are samples. The address
// can pick one to look at: ?sample=send|low|stopped|none&page=apps&check=home
const query = new URLSearchParams(location.search);
const data = isTauri()
  ? createAppData()
  : createSampleData({
      scenario: SCENARIOS.find((x) => x === query.get("sample")),
      checkEnds: query.get("check") === "home" ? "home" : "leak",
    });
const start = TABS.find(([key]) => key === query.get("page"))?.[0];

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App data={data} start={start} />
  </StrictMode>,
);
