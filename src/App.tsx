import { useEffect, useState, useSyncExternalStore } from "react";
import { DataProvider, useData } from "./data/context";
import type { AppInfo, QuotaData } from "./data/types";
import { Apps } from "./pages/Apps";
import { Check } from "./pages/Check";
import { Home, type Room } from "./pages/Home";
import { Rules } from "./pages/Rules";
import { Setup } from "./pages/Setup";
import { HelperSetup } from "./ui/HelperSetup";
import { Icon, TABS, type Tab } from "./ui/icons";
import { Notices } from "./ui/Notices";
import { OtherVpnSheet, VpnSheet } from "./ui/Sheet";

const WIDE = "(min-width: 760px)";
const useWide = () =>
  useSyncExternalStore(
    (changed) => {
      const query = matchMedia(WIDE);
      query.addEventListener("change", changed);
      return () => query.removeEventListener("change", changed);
    },
    () => matchMedia(WIDE).matches,
    () => true,
  );

export function App({ data, start = "home" }: { data: QuotaData; start?: Tab }) {
  return (
    <DataProvider value={data}>
      <Shell start={start} />
    </DataProvider>
  );
}

function Shell({ start }: { start: Tab }) {
  const [s, data] = useData();
  const wide = useWide();
  const [tab, setTab] = useState<Tab>(start);
  const [room, setRoom] = useState<Room>("pc");
  const [asking, setAsking] = useState<AppInfo | null>(null);
  useEffect(() => {
    document.querySelector(".view")?.scrollTo(0, 0);
  }, [tab]);

  const pause = (a: AppInfo) => {
    if (a.device === "phone" && !s.rules.pausePhone && !s.underpass) setAsking(a);
    else data.setPaused(a.id, true);
  };

  return (
    <div className={wide ? "app pc" : "app phone"}>
      <header className="bar">
        <b className="brand">Lastgig</b>
        {s.sample && <span className="sample">Sample data</span>}
      </header>
      <nav aria-label="Pages">
        {TABS.map(([key, label]) => (
          <button key={key} aria-current={tab === key ? "page" : undefined} onClick={() => setTab(key)}>
            <Icon name={key} />
            <span>{key === "check" && !wide ? "Check" : label}</span>
          </button>
        ))}
      </nav>
      <Notices />
      <main className="view" data-page={tab}>
        {tab === "home" && <Home wide={wide} openRoom={(r) => { setRoom(r); setTab("apps"); }} />}
        {tab === "apps" && <Apps room={room} setRoom={setRoom} pause={pause} />}
        {tab === "check" && <Check wide={wide} pause={pause} />}
        {tab === "rules" && <Rules />}
        {tab === "setup" && <Setup />}
        <HelperSetup setup={tab === "setup"} />
      </main>
      {s.askVpn && <OtherVpnSheet yes={() => data.answerVpn(true)} no={() => data.answerVpn(false)} />}
      {asking && (
        <VpnSheet
          app={asking}
          no={() => setAsking(null)}
          yes={() => {
            data.setRules({ pausePhone: true });
            data.setPaused(asking.id, true);
            setAsking(null);
          }}
        />
      )}
    </div>
  );
}
