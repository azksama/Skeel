import { createContext, useContext } from "react";
import type { AppSettings, HarnessStatus, ServerStatus, SkillMeta } from "../types";

import type { useMaintenance } from "./maintenance";

export type View = "home" | "skills" | "catalog" | "updates" | "copies" | "import" | "editors" | "playground" | "activity";

export interface Workspace {
  settings: AppSettings;
  status: ServerStatus;
  skills: SkillMeta[];
  harnesses: HarnessStatus[];
  editors: HarnessStatus[];
  selectedSlug: string | null;
  selectSkill: (slug: string | null) => void;
  navigate: (view: View) => void;
  showSettings: () => void;
  showIntegrations: () => void;
  maintenance: ReturnType<typeof useMaintenance>;
  libraryReady: boolean;
  refresh: () => Promise<void>;
  refreshStatus: () => Promise<void>;
  save: (patch: Partial<AppSettings>) => Promise<void>;
  autostartBusy: boolean;
  toggleAutostart: () => Promise<void>;
  notify: (message: string, error?: boolean) => void;
}

export const WorkspaceContext = createContext<Workspace | null>(null);
export function useWorkspace() {
  const workspace = useContext(WorkspaceContext);
  if (!workspace) throw new Error("Missing Skeel workspace");
  return workspace;
}

const editorOrder = ["t3-code", "claude-code", "codex", "cursor", "vscode", "claude-desktop", "opencode", "antigravity"];
export function orderEditors(harnesses: HarnessStatus[]) {
  const rank = (h: HarnessStatus) => {
    const index = editorOrder.indexOf(h.id);
    return index === -1 ? editorOrder.length : index;
  };
  return harnesses.filter((h) => h.mcpConfigPath).sort((a, b) => rank(a) - rank(b));
}

export function editorName(h: HarnessStatus) {
  const labels: Record<string, string> = { codex: "Codex", antigravity: "Antigravity", vscode: "VS Code" };
  return labels[h.id] ?? h.name;
}

export function skillFiles(skill: SkillMeta) {
  const paths = [...skill.files, ...skill.scripts].map((p) => p.replace(/\\/g, "/").replace(/^\.?\//, ""));
  const main = paths.includes("SKILL.md") ? "SKILL.md" : paths.find((p) => p.toLowerCase() === "skill.md");
  return [...new Set([main ?? "SKILL.md", ...paths.filter(Boolean)])];
}

export function displayPath(path: string) {
  return path.replace(/\\/g, "/").replace(/^\/\/\?\//, "").replace(/^(?:[A-Za-z]:\/Users|\/Users|\/home)\/[^/]+(?=\/)/i, "~");
}
