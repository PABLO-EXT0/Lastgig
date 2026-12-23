/**
 * Everything the pages know comes through `QuotaData`. To wire the app to the
 * Rust core, write another implementation of it; the pages stay as they are.
 */

export type Device = "pc" | "phone";

export interface AppInfo {
  id: string;
  name: string;
  device: Device;
  paused: boolean;
  /** A row standing for several small apps. It cannot be paused. */
  group?: boolean;
  /** Its downloads pick up where they stopped after a pause. */
  resumes?: boolean;
}

export interface Usage {
  /** Internet use this month. */
  monthGb: number;
  rateMBs: number;
}

/** Numbers measured right now. It exists only while measuring is running. */
export interface Reading {
  leftGb: number;
  daysLeft: number;
  /** Days the plan runs out before the reset at this pace; 0 if it lasts. */
  shortByDays: number;
  nothingUsed: boolean;
  todayShareGb: number;
  /** By app id. An app with no entry has no reading. */
  apps: Record<string, Usage>;
  /** Provider's number minus what the PC and phone counted. */
  otherGb: number | null;
  /** Moved between PC and phone this month, never counted. */
  localGb: number;
  localRateMBs: number;
  /** Most of the internet traffic right now is going out. */
  uploading: boolean;
}

export type Measuring =
  | { measuring: "live"; reading: Reading }
  | { measuring: "stopped"; reading: null }
  | { measuring: "none"; reading: null };

export interface Plan {
  sizeGb: number;
  /** Day of the month the plan starts again. */
  resetDay: number;
}

export type MeteredSystem = "linux" | "windows" | "android";

export interface Rules {
  warnAtGb: number[];
  dailyWarning: boolean;
  bigGuard: boolean;
  bigAtGb: number;
  autoPause: boolean;
  autoAtGb: number;
  /** Apps that keep their internet when the rest are paused. */
  allowed: string[];
  /** Pausing phone apps is on (it takes Android's VPN slot). */
  pausePhone: boolean;
}

export type DeviceState = "connected" | "stopped" | "not-paired" | "needs-permission";

export type FileCheck =
  | { phase: "idle" }
  | { phase: "run"; localGb: number; leakGb: number }
  | { phase: "done"; localGb: number; leaks: { appId: string; gb: number }[] };

export type Snapshot = Measuring & {
  /** True when the numbers are made up; the screen says so. */
  sample: boolean;
  plan: Plan | null;
  apps: AppInfo[];
  /** False when nothing can pause, for instance with the helper gone. */
  canPause: boolean;
  rules: Rules;
  metered: Record<MeteredSystem, boolean>;
  devices: Record<Device, DeviceState>;
  router: "unasked" | "no-answer";
  check: FileCheck;
};

export type ProviderResult =
  | { kind: "set"; otherGb: number }
  | { kind: "devices-counted-more" }
  | { kind: "saved" }
  | { kind: "out-of-range"; maxGb: number };

export interface QuotaData {
  subscribe(listener: () => void): () => void;
  /** The same object until something changes. */
  snapshot(): Snapshot;
  setPaused(appId: string, paused: boolean): void;
  setRules(change: Partial<Rules>): void;
  setPlan(plan: Plan): void;
  setProviderLeft(gb: number): ProviderResult;
  setMetered(system: MeteredSystem): void;
  /** Pair the phone, or ask for the permission measuring needs. */
  connectDevice(device: Device): void;
  askRouter(): void;
  startCheck(): void;
  resetCheck(): void;
}
