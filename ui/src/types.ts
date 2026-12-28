export type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };

export type FieldType = "toggle" | "text" | "textarea" | "password" | "number" | "range" | "select" | "color";

export interface SelectOption {
  value: string;
  label: string;
}

export interface FieldDef {
  key: string;
  label: string;
  description?: string | null;
  type: FieldType;
  default?: JsonValue | null;
  options?: SelectOption[];
  min?: number | null;
  max?: number | null;
  step?: number | null;
  placeholder?: string | null;
  unit?: string | null;
  required?: boolean;
  rows?: number | null;
  maxLength?: number | null;
}

export type ActionStyle = "primary" | "secondary" | "danger";

export interface ActionDef {
  id: string;
  label: string;
  description?: string | null;
  icon?: string | null;
  style?: ActionStyle | null;
  confirm?: string | null;
  inputs?: FieldDef[];
}

export type ModuleStatus = "notInstalled" | "disabled" | "idle" | "running" | "error" | "incompatible";

export interface RuntimeView {
  process: "running" | "stopped" | "error";
  pid: number | null;
  startedAt: string | null;
  lastError: string | null;
}

export interface ModuleView {
  id: string;
  name: string;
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
  status: ModuleStatus;
  runtime: RuntimeView;
  settingsSchema: FieldDef[];
  actions: ActionDef[];
  settings: Record<string, JsonValue>;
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
  runtimeIdleMinutes: number;
  githubToken: string;
  seededDemos: boolean;
  enabled: Record<string, boolean>;
  moduleSettings: Record<string, Record<string, JsonValue>>;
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
  runtimeIdleMinutes?: number;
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

export interface StatsBlock {
  type: "stats";
  items: Array<{ label: string; value: string; hint?: string | null }>;
}

export interface ListBlock {
  type: "list";
  title?: string | null;
  empty?: string | null;
  items: Array<{ title: string; subtitle?: string | null; badge?: string | null }>;
}

export interface TextBlock {
  type: "text";
  title?: string | null;
  text: string;
}

export interface CalloutBlock {
  type: "callout";
  tone?: "info" | "success" | "warning" | "danger" | string;
  title?: string | null;
  text: string;
}

export type PanelBlock = StatsBlock | ListBlock | TextBlock | CalloutBlock | { type: string; [key: string]: unknown };

export interface PanelData {
  blocks: PanelBlock[];
}

export interface ActionResponse {
  message: string | null;
  panel: PanelData | null;
  panelError: string | null;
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
  | { type: "panelInvalidate"; moduleId: string }
  | { type: "exit" };
