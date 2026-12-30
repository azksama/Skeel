export type McpTransport = "stdio" | "http";

export interface SkillMeta {
  slug: string;
  name: string;
  description: string;
  tags: string[];
  inferredTags?: string[];
  author?: string | null;
  estimatedTokens: number;
  path: string;
  files: string[];
  scripts: string[];
  source: string | null;
  installedAt: string;
  sizeBytes: number;
}

export interface SkillSearchResult {
  slug: string;
  name: string;
  description: string;
  tags: string[];
  score: number;
  snippet: string;
  files: string[];
  scripts: string[];
}

export interface SkillReadResult {
  estimatedTokens: number;
  skill: string;
  path: string;
  content: string;
  sizeBytes: number;
}

export interface InstallRequest {
  source: string;
  name?: string | null;
  overwrite?: boolean;
}

export interface InstallResult {
  slug: string;
  name: string;
  description: string;
  filesCount: number;
  path: string;
  overwritten: boolean;
}

export interface UninstallResult {
  slug: string;
  removed: boolean;
}

export interface ExecuteRequest {
  code: string;
  skill?: string | null;
  timeoutMs?: number | null;
}

export interface ExecuteResult {
  ok: boolean;
  result: unknown;
  logs: string[];
  durationMs: number;
  error: string | null;
}

export interface DiscoveredSkill {
  name: string;
  slug: string;
  description: string;
  sourcePath: string;
  harnessId: string;
  harnessName: string;
  isDirectory: boolean;
  alreadyInStore: boolean;
  storedSlug?: string | null;
  copyState?: "identical" | "changed" | "nameOnly" | null;
}

export interface HarnessStatus {
  id: string;
  name: string;
  detected: boolean;
  skillsDirs: string[];
  mcpConfigPath: string;
  mcpConfigFormat: string;
  mcpInstalled: boolean;
  guideStatus?: "installed" | "conflict" | "missing" | "mcp";
  mcpTransport: McpTransport | null;
  discoveredSkills: DiscoveredSkill[];
}

export interface ImportRequest {
  skillPaths: string[];
  deleteSources: boolean;
  overwrite: boolean;
}

export interface ImportItemOutcome {
  sourcePath: string;
  slug: string | null;
  status: "imported" | "skipped" | "error";
  deletedSource: boolean;
  message: string;
}

export interface ImportReport {
  importedCount: number;
  deletedCount: number;
  skippedCount: number;
  errorCount: number;
  items: ImportItemOutcome[];
}

export interface McpInstallResult {
  harnessId: string;
  harnessName: string;
  configPath: string;
  backupPath: string | null;
  installed: boolean;
  transport: McpTransport;
  message: string;
}

export interface ServerStatus {
  running: boolean;
  port: number;
  httpUrl: string;
  stdioCommand: string;
  stdioArgs: string[];
  storePath: string;
  skillsCount: number;
  toolCallsCount: number;
  autostartEnabled: boolean;
  platform: string;
}

export interface SkillCollection { name: string; slugs: string[] }

export interface DiscoveryProfile {
  technologies: string[];
  categories: string[];
  collections: string[];
  preferred: string[];
  history: boolean;
  codexGuide?: boolean;
  autoResolve?: boolean;
}

export interface AppSettings {
  projects?: Record<string, DiscoveryProfile>;
  collections?: SkillCollection[];
  port: number;
  preferredTransport: McpTransport;
  httpReadOnly: boolean;
  customScanDirs: string[];
  language: "fr" | "en" | "de" | "zh-Hans" | "zh-Hant" | "ja" | "ko";
  onboardingCompleted: boolean;
  syncHarnessSkills: boolean;
  deleteSourcesOnImport: boolean;
  updateChannel: "stable" | "beta";
  checkAppUpdates: boolean;
  checkSkillUpdates: boolean;
  apiPriceModel?: string | null;
  apiInputPrice?: number | null;
}

export interface RepoSource { repo: string; branch: string; path: string }
export interface SkillVersion {
  slug: string;
  source: RepoSource | null;
  kind: "verified" | "tracked" | "github" | "catalog" | "partial" | "metadata" | "git" | "unknown";
  state: "current" | "updated" | "modified" | "removed" | "unchecked" | "unlinked" | "update" | "candidate" | "error";
  revision: string | null;
  latest: string | null;
  digest: string;
  automatic: boolean;
  backup: string | null;
  message: string | null;
}

export interface UpdateStatus {
  current: string;
  latest: string | null;
  size: number;
  channel: "stable" | "beta";
  canInstall: boolean;
}

export interface ToolTotals {
  savedByModel?: Record<string, number>;
  consumedByModel?: Record<string, number>;
  calls: number;
  consumedTokens: number;
  savedTokens: number;
}
export interface TokenMetrics {
  legacySavedTokens?: number;
  savedByModel?: Record<string, number>;
  consumedByModel?: Record<string, number>;
  daily?: Record<string, Record<string, ToolTotals>>;
  totalCalls: number;
  searchCalls: number;
  resolveCalls?: number;
  readCalls: number;
  executeCalls: number;
  installCalls: number;
  uninstallCalls: number;
  consumedTokens: number;
  baselineTokens: number;
  savedTokens: number;
  savingsPercent: number;
  storeFullLoadTokens: number;
  estimationMethod: string;
  updatedAt: string | null;
}

export interface OnboardingSavingsEstimate {
  skillsCount: number;
  fullLoadTokens: number;
  filteredTokens: number;
  savedTokens: number;
  savingsPercent: number;
  exampleSlug: string | null;
  exampleName: string | null;
  estimationMethod: string;
}
