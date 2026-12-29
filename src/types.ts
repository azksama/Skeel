export type McpTransport = "stdio" | "http";

export interface SkillMeta {
  slug: string;
  name: string;
  description: string;
  tags: string[];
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
}

export interface HarnessStatus {
  id: string;
  name: string;
  detected: boolean;
  skillsDirs: string[];
  mcpConfigPath: string;
  mcpConfigFormat: string;
  mcpInstalled: boolean;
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

export interface AppSettings {
  port: number;
  preferredTransport: McpTransport;
  customScanDirs: string[];
  language: "fr" | "en";
  onboardingCompleted: boolean;
  deleteSourcesOnImport: boolean;
}

export interface TokenMetrics {
  totalCalls: number;
  searchCalls: number;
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
