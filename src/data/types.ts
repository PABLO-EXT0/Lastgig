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
  /** Its downloads pick up where they stopped after a pause. */
  resumes?: boolean;
  /** false: this device cannot pause it. */
  pausable?: boolean;
  /** Asked to be paused, and still has internet. */
  pending?: boolean;
  /** Why the door is shut, or why it isn't yet. */
  note?: string;
}

export type NoticeAction = "dismiss" | "resume" | "pause-rest";

/** A warning or a problem, shown above every page until it is answered. */
export interface Notice {
  id: string;
  text: string;
  actions: { label: string; act: NoticeAction }[];
}

/** What is wrong with the PC helper, and what to type to put it right. */
export interface HelperHelp {
  title: string;
  text: string;
  commands: string[];
}

export interface Usage {
  /** Internet use this month. */
  monthGb: number;
  /** null where the system gives no live rate. */
  rateMBs: number | null;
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
  /** Each device's month, where the app rows don't add up to it. null: not current. */
  totals?: Record<Device, number | null>;
  /** What the numbers leave out. */
  note?: string;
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

export type DeviceState = "connected" | "stopped" | "out-of-date" | "not-paired" | "needs-permission";

/** What this build can do; the screens leave out the rest. */
export interface Features {
  /** Warnings and pausing happen. */
  acts: boolean;
  pausePhone: boolean;
  check: boolean;
  /** The big download rule runs on this device. */
  bigGuard: boolean;
  router: boolean;
  metered: boolean;
}

export interface PairedState {
  role: Device;
  devices: { key: string; name: string }[];
  /** Unix milliseconds. */
  syncedAt: number | null;
  /** The code on screen on the PC. */
  offer: { svg: string; text: string } | null;
  scanning: boolean;
  busy: boolean;
  message: string;
}

export interface Leak {
  appId: string;
  gb: number;
  name?: string;
  device?: Device;
}

export type FileCheck =
  | { phase: "idle" }
  | { phase: "run" | "waiting"; localGb: number; leakGb: number }
  | {
      phase: "done";
      localGb: number;
      leaks: Leak[];
      /** Missing: the sum of `leaks`. */
      leakGb?: number;
      /** false: the phone had not reported all of the transfer. */
      complete?: boolean;
    };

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
  features: Features;
  /** Pairing and sync. Missing in the sample data. */
  link?: PairedState;
  notices?: Notice[];
  /** Apps that can be kept online when the rest are paused; else `apps`. */
  choices?: { id: string; name: string }[];
  /** Why measuring is not running. */
  stopped?: string;
  /** Why nothing here can be paused. */
  pauseNote?: string;
  /** Phone: pausing goes through the Underpass VPN, so no VPN slot is taken. */
  underpass?: boolean;
  helper?: HelperHelp;
  /** Another VPN is on; pausing waits for the person to agree to drop it. */
  askVpn?: boolean;
};

export interface LinkActions {
  /** PC: show a code. */
  startPairing(): void;
  cancelPairing(): void;
  /** Phone: pair with a pasted or scanned code. */
  pairWith(code: string): void;
  scan(): void;
  cancelScan(): void;
  removeDevice(key: string): void;
}

export type ProviderResult =
  | { kind: "set"; otherGb: number }
  | { kind: "devices-counted-more" }
  | { kind: "saved" }
  | { kind: "no-plan" }
  | { kind: "failed"; reason: string }
  | { kind: "out-of-range"; maxGb: number };

export interface QuotaData {
  subscribe(listener: () => void): () => void;
  /** The same object until something changes. */
  snapshot(): Snapshot;
  setPaused(appId: string, paused: boolean): void;
  setRules(change: Partial<Rules>): void;
  setPlan(plan: Plan): void;
  setProviderLeft(gb: number): Promise<ProviderResult>;
  setMetered(system: MeteredSystem): void;
  /** Pair the phone, or ask for the permission measuring needs. */
  connectDevice(device: Device): void;
  askRouter(): void;
  startCheck(): void;
  /** The transfer is over. `force` shows the result without waiting. */
  stopCheck(force?: boolean): void;
  resetCheck(): void;
  resumeAll(): void;
  act(notice: string, action: NoticeAction): void;
  answerVpn(replace: boolean): void;
  link?: LinkActions;
}
