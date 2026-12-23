import { createContext, useContext, useSyncExternalStore } from "react";
import type { QuotaData, Snapshot } from "./types";

const DataContext = createContext<QuotaData | null>(null);
export const DataProvider = DataContext.Provider;

export function useData(): [Snapshot, QuotaData] {
  const data = useContext(DataContext);
  if (!data) throw new Error("No DataProvider");
  const snapshot = useSyncExternalStore(data.subscribe, data.snapshot, data.snapshot);
  return [snapshot, data];
}
