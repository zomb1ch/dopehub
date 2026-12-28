export type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };

export type ModuleKind = "program" | "tweak" | "driver";
export type ModuleStatus = "notInstalled" | "disabled" | "installed" | "running" | "applied" | "error";

export interface RuntimeView {
  process: "running" | "stopped";
  pid: number | null;
  startedAt: string | null;
}

export interface ModuleView {
  id: string;
  name: string;
  kind: ModuleKind;
  installedVersion: string | null;
  latestVersion: string | null;
  summary: string;
  description: string;
  author: string;
  category: string;
  icon: string;
  accent: string;
  repo: string;
  homepage: string;
  installed: boolean;
  bundledAvailable: boolean;
  enabled: boolean;
  compatible: boolean;
  updateAvailable: boolean;
  elevated: boolean;
  status: ModuleStatus;
  runtime: RuntimeView;
  lastError: string | null;
  permissions: string[];
  timeoutMs: number;
  installedAt: string | null;
  source: "github" | "bundled" | "local";
}

export interface ConfigView {
  hubRepo: string;
  catalogRepo: string;
  catalogBranch: string;
  autoCheckUpdates: boolean;
  checkIntervalHours: number;
  autoUpdateHub: boolean;
  autoUpdateModules: boolean;
  githubToken: string;
  seededDemos: boolean;
  enabled: Record<string, boolean>;
  repoOverrides: Record<string, string>;
  lastUpdateCheck: string | null;
}

export interface ConfigPatch {
  hubRepo?: string;
  catalogRepo?: string;
  catalogBranch?: string;
  autoCheckUpdates?: boolean;
  checkIntervalHours?: number;
  autoUpdateHub?: boolean;
  autoUpdateModules?: boolean;
  githubToken?: string;
}

export type HubUpdateState = "disabled" | "idle" | "up_to_date" | "available" | "downloading" | "ready" | "error";

export interface HubUpdateView {
  configured: boolean;
  currentVersion: string;
  latestVersion: string | null;
  available: boolean;
  notes: string | null;
  publishedAt: string | null;
  assetName: string | null;
  size: number | null;
  state: HubUpdateState;
  error: string | null;
  checkedAt: string | null;
}

export interface CatalogView {
  source: "builtin" | "cache" | "github";
  fetchedAt: string | null;
  error: string | null;
  remoteCount: number;
}

export interface AppInfo {
  name: string;
  version: string;
  dataDir: string;
  logsDir: string;
  startupMs: number;
  platform: string;
}

export interface BootstrapState {
  app: AppInfo;
  config: ConfigView;
  githubTokenSet: boolean;
  modules: ModuleView[];
  hubUpdate: HubUpdateView;
  catalog: CatalogView;
  updateChecking: boolean;
  lastUpdateCheck: string | null;
}

export type Page = { name: "overview" } | { name: "modules" } | { name: "updates" } | { name: "settings" } | { name: "module"; id: string };

export type ToastLevel = "info" | "success" | "warning" | "error";

export interface ToastItem {
  id: number;
  level: ToastLevel;
  title: string;
  body: string;
}

export interface RpcOutcome<T = unknown> {
  ok: boolean;
  data: T;
  error: string | null;
}

export type HubEvent =
  | { type: "response"; id: number; payload: RpcOutcome }
  | { type: "refresh" }
  | { type: "toast"; title: string; body: string; level: ToastLevel }
  | { type: "exit" };
