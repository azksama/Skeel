import { invoke } from "@tauri-apps/api/core";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppSettings,
  OnboardingSavingsEstimate,
  TokenMetrics,
  ExecuteRequest,
  ExecuteResult,
  HarnessStatus,
  ImportReport,
  ImportRequest,
  InstallRequest,
  InstallResult,
  McpInstallResult,
  McpTransport,
  ServerStatus,
  SkillMeta,
  SkillReadResult,
  SkillSearchResult,
  UninstallResult,
} from "../types";
import { errorMessage } from "../lib/format";
import { mockReadImpl, mockSearchImpl, type MockSkillRecord } from "./preview";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw new Error(errorMessage(err));
  }
}

/* -------------------------------------------------------------------------- */
/*                       Mock de prévisualisation navigateur                  */
/* -------------------------------------------------------------------------- */

interface MockState {
  status: ServerStatus;
  settings: AppSettings;
  skills: Map<string, MockSkillRecord>;
  harnesses: HarnessStatus[];
  autostart: boolean;
  metrics: TokenMetrics;
}

const MOCK_DEFAULT_PORT = 4123;

function slugify(input: string): string {
  const normalized = input
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return normalized || "skill";
}

function humanize(slug: string): string {
  return slug
    .split("-")
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}

// Exemples de la maquette. La bibliothèque reste vide jusqu’au premier import.
const demoFiles: Record<string, Record<string, string>> = {
  accessibility: {
    "SKILL.md": [
      "# Audit d’accessibilité",
      "",
      "Parcourez l’interface sans souris. Signalez chaque obstacle et précisez comment le reproduire, de la première action au résultat obtenu.",
      "",
      "## Parcours de vérification",
      "",
      "1. Utilisez Tab pour atteindre toutes les commandes visibles.",
      "2. Vérifiez que le focus se distingue sur les fonds clairs et sombres.",
      "3. Fermez un dialogue avec Échap et vérifiez le retour du focus.",
      "",
      "## Script associé",
      "",
      "```sh",
      "node scripts/check-focus.mjs",
      "```",
      "",
      "## Compte rendu",
      "",
      "Pour chaque obstacle, notez l’élément concerné, les touches pressées et l’effet observé. Précisez le navigateur et la méthode de saisie.",
      "Indiquez dans quel ordre les commandes devraient recevoir le focus. Consultez les références pour les fenêtres de dialogue et les déplacements au clavier.",
    ].join("\n"),
    "references/keyboard.md": "# Navigation au clavier\n\nParcourez la page avec Tab puis revenez au point de départ avec Maj + Tab.",
    "references/focus.md": "# Visibilité du focus et ordre de tabulation\n\nVérifiez que le contour reste visible à chaque étape.",
    "references/dialogs.md": "# Ouverture et fermeture des boîtes de dialogue\n\nÀ la fermeture, rendez le focus au bouton d’ouverture.",
    "scripts/check-focus.mjs": [
      "const currentFocus = () => document.activeElement;",
      "export async function checkFocus(page) {",
      "  const before = await page.evaluateHandle(currentFocus);",
      '  await page.keyboard.press("Tab");',
      "  return page.evaluate(el => el !== document.activeElement, before);",
      "}",
    ].join("\n"),
  },
};

function emptyMetrics(): TokenMetrics {
  return {
    totalCalls: 0, searchCalls: 0, resolveCalls: 0, readCalls: 0, executeCalls: 0, installCalls: 0, uninstallCalls: 0,
    consumedTokens: 0, baselineTokens: 0, savedTokens: 0, savingsPercent: 0,
    storeFullLoadTokens: 0, estimationMethod: "local_chars_div_4", updatedAt: null,
  };
}

function estimateTokens(content: string): number {
  return Math.ceil(Array.from(content).length / 4);
}

function fullLoad(records: Iterable<MockSkillRecord>): number {
  let total = 0;
  for (const record of records) total += estimateTokens(record.files["SKILL.md"]);
  return total;
}

function buildMockHarnesses(extraDirs: string[]): HarnessStatus[] {
  const home = (relative: string) => `C:\\Users\\demo\\${relative.replace(/\//g, "\\")}`;
  const roaming = "AppData/Roaming";
  const code = `${roaming}/Code/User`;
  const extension = (id: string, file = "mcp_settings.json") =>
    `${code}/globalStorage/${id}/settings/${file}`;
  const client = (
    id: string,
    name: string,
    config: string,
    skills: string[] = [],
    format = "json",
    detected = false,
    transport: McpTransport | null = null,
  ): HarnessStatus => ({
    id,
    name,
    detected,
    skillsDirs: skills.map(home),
    mcpConfigPath: config ? home(config) : "",
    mcpConfigFormat: format,
    mcpInstalled: transport !== null,
    mcpTransport: transport,
    discoveredSkills: [],
  });
  const base = [
    client("claude-code", "Claude Code", ".claude.json", [".claude/skills"], "json", true),
    client("t3-code", "T3 Code", ".t3/userdata/settings.json", [], "t3code", true),
    client("claude-desktop", "Claude Desktop", `${roaming}/Claude/claude_desktop_config.json`, [], "json", true),
    client("antigravity", "Google Antigravity", ".gemini/antigravity/mcp_config.json",
      [".gemini/skills", ".gemini/antigravity/skills", ".gemini/config/skills"], "json", true),
    client("opencode", "OpenCode", ".config/opencode/opencode.json",
      [".config/opencode/skills", `${roaming}/opencode/skills`], "opencode", true),
    client("codex", "OpenAI Codex", ".codex/config.toml", [".codex/skills"], "toml", true),
    client("cursor", "Cursor", ".cursor/mcp.json", [".cursor/skills"], "json", true),
    client("windsurf", "Windsurf", ".codeium/windsurf/mcp_config.json", [".codeium/windsurf/skills"], "windsurf"),
    client("vscode", "VS Code / Copilot", `${code}/mcp.json`, [".copilot/skills"], "vscode", true),
    client("zed", "Zed", `${roaming}/Zed/settings.json`, [], "zed"),
    client("gemini-cli", "Gemini CLI", ".gemini/settings.json", [".gemini/skills"], "json"),
    client("copilot-cli", "GitHub Copilot CLI", ".copilot/mcp-config.json", [".copilot/skills"], "json"),
    client("cline", "Cline (VS Code)", extension("saoudrizwan.claude-dev", "cline_mcp_settings.json"), [".cline/skills"]),
    client("roo-code", "Roo Code (VS Code)", extension("rooveterinaryinc.roo-cline"), [".roo/skills"]),
    client("kilo-code", "Kilo Code (VS Code)", extension("kilocode.kilo-code"), [".kilocode/skills"]),
    client("kiro", "Kiro", ".kiro/settings/mcp.json", [".kiro/skills"]),
    client("trae", "Trae", ".trae/mcp.json", [".trae/skills"]),
    client("amp", "Amp", ".config/amp/settings.json", [".config/agents/skills"], "amp"),
    client("continue", "Continue", ".continue/mcpServers/skeel.json"),
    client("factory", "Factory Droid", ".factory/mcp.json", [".factory/skills"]),
    client("amazon-q", "Amazon Q CLI", ".aws/amazonq/mcp.json"),
    client("agents-global", "Agents Standard (.agents/skills)", "", [".agents/skills"], "none", true),
  ];

  const addSkill = (
    id: string, slug: string, name: string, description: string, relative: string, alreadyInStore = false,
  ) => {
    const harness = base.find((item) => item.id === id)!;
    harness.discoveredSkills.push({
      name, slug, description, sourcePath: home(relative),
      harnessId: id, harnessName: harness.name,
      isDirectory: !relative.endsWith(".md"), alreadyInStore,
    });
  };
  const examples = [
    ["claude-code", "accessibility", "Tester une interface au clavier."],
    ["claude-code", "api-contracts", "Valider les réponses d’une API."],
    ["claude-code", "git-review", "Examiner les changements d’une PR."],
    ["codex", "docker-check", "Relire la configuration Docker."],
    ["codex", "pdf-extract", "Extraire les tableaux d’un PDF."],
    ["codex", "readme-writer", "Documenter un projet."],
    ["opencode", "release-notes", "Résumer une nouvelle version."],
    ["opencode", "sql-review", "Vérifier une requête SQL."],
    ["cursor", "test-plan", "Préparer les tests de bout en bout."],
    ["cursor", "typescript", "Examiner le typage d’une fonction."],
    ["antigravity", "user-flows", "Décrire les parcours de navigation."],
    ["antigravity", "web-perf", "Mesurer la vitesse d’affichage."],
  ];
  for (const [id, slug, description] of examples) {
    const dir = base.find((item) => item.id === id)!.skillsDirs[0];
    addSkill(id, slug, humanize(slug), description, `${dir.slice(home("").length)}\\${slug}`);
  }

  if (extraDirs.length) {
    const workspace = client("workspace-custom", "Dossiers projets", "", [], "none", true);
    workspace.skillsDirs = [...new Set(extraDirs.map((dir) => dir.replace(/[\\/]+$/, "")))];
    workspace.discoveredSkills = workspace.skillsDirs.map((dir) => {
      const baseName = dir.split(/[\\/]/).pop() || "projet";
      return {
        name: `${humanize(baseName)} — Conventions`,
        slug: slugify(`${baseName}-conventions`),
        description: `Conventions et bonnes pratiques détectées dans ${baseName}.`,
        sourcePath: `${dir}\\${baseName}-conventions`,
        harnessId: workspace.id,
        harnessName: workspace.name,
        isDirectory: true,
        alreadyInStore: false,
      };
    });
    base.push(workspace);
  }
  return base;
}

let mockState: MockState | null = null;

function getMock(): MockState {
  if (mockState) return mockState;
  try {
    const saved = sessionStorage.getItem("skeel.preview.v1");
    if (saved) {
      const state = JSON.parse(saved);
      return (mockState = { ...state, skills: new Map(state.skills) });
    }
  } catch {
    // Une session privée peut refuser le stockage.
  }
  const settings: AppSettings = {
    port: MOCK_DEFAULT_PORT,
    preferredTransport: "stdio",
    httpReadOnly: false,
    customScanDirs: [],
    language: "fr",
    onboardingCompleted: false,
    syncHarnessSkills: false,
    updateChannel: "stable", checkAppUpdates: true, checkSkillUpdates: true,
    deleteSourcesOnImport: false,
  };
  const skills = new Map<string, MockSkillRecord>();

  mockState = {
    status: {
      running: true,
      port: MOCK_DEFAULT_PORT,
      httpUrl: `http://127.0.0.1:${MOCK_DEFAULT_PORT}/mcp`,
      stdioCommand: "C:\\Program Files\\Skeel\\skeel.exe",
      stdioArgs: ["--mcp-stdio"],
      storePath: "C:\\Users\\demo\\.skeel\\skills",
      skillsCount: skills.size,
      toolCallsCount: 0,
      autostartEnabled: false,
      platform: "windows",
    },
    settings,
    skills,
    harnesses: buildMockHarnesses(settings.customScanDirs),
    autostart: false,
    metrics: emptyMetrics(),
  };
  return mockState;
}

function mockSlugFromSource(source: string): string {
  let cleaned = source.trim().replace(/[?#].*$/, "").replace(/[\\/]+$/, "");
  const isUrl = /^https?:\/\//i.test(cleaned);
  let raw: string;
  if (isUrl) {
    try {
      const url = new URL(cleaned);
      const segments = url.pathname.split("/").filter(Boolean);
      raw = segments[segments.length - 1] || url.hostname;
      if (/^(skill|readme)\.md$/i.test(raw) && segments.length >= 2) {
        raw = segments[segments.length - 2];
      }
      raw = decodeURIComponent(raw);
    } catch {
      raw = cleaned;
    }
  } else {
    const parts = cleaned.split(/[\\/]/).filter(Boolean);
    raw = parts[parts.length - 1] || "skill";
    if (/^(skill|readme)\.md$/i.test(raw) && parts.length >= 2) {
      raw = parts[parts.length - 2];
    }
  }
  raw = raw.replace(/\.(md|zip)$/i, "");
  return slugify(raw);
}

function mockMarkdown(slug: string, name: string, description: string, source: string): string {
  return [
    `# ${name}`,
    "",
    description,
    "",
    "## Origine",
    "",
    `- Source : \`${source}\``,
    `- Slug : \`${slug}\``,
    "",
    "## Instructions",
    "",
    "1. Lire attentivement le contexte fourni par l'utilisateur.",
    "2. Appliquer la méthode décrite dans ce skill étape par étape.",
    "3. Vérifier le résultat avant de répondre.",
    "",
    "## Résultat attendu",
    "",
    "Distinguer les observations des hypothèses et décrire la procédure de vérification. Pour chaque anomalie, citer le fichier et la section concernés. Si une information manque, le signaler dans le compte rendu.",
    "",
    "> Skill de démonstration généré par l'aperçu navigateur Skeel.",
  ].join("\n");
}

function mockRegisterSkill(
  state: MockState,
  slug: string,
  name: string,
  description: string,
  source: string,
  files: Record<string, string>,
): MockSkillRecord {
  const fileNames = Object.keys(files);
  const record: MockSkillRecord = {
    meta: {
      slug,
      name,
      description,
      tags: ["importé"],
      path: `${state.status.storePath}\\${slug}`,
      files: fileNames,
      scripts: fileNames.filter((f) => f.startsWith("scripts/")),
      source,
      installedAt: new Date().toISOString(),
      estimatedTokens: estimateTokens(files["SKILL.md"]),
      sizeBytes: Object.values(files).reduce((acc, content) => acc + content.length, 0),
    },
    files,
  };
  state.skills.set(slug, record);
  state.status.skillsCount = state.skills.size;
  return record;
}

function savePreview(state: MockState): void {
  try {
    sessionStorage.setItem("skeel.preview.v1", JSON.stringify({ ...state, skills: [...state.skills] }));
  } catch {
    // L’aperçu reste utilisable en mémoire.
  }
}

function mockInstallImpl(state: MockState, request: InstallRequest): InstallResult {
  const source = request.source.trim();
  if (!source) throw new Error("La source du skill est requise (chemin ou URL).");
  const slug = request.name?.trim() ? slugify(request.name) : mockSlugFromSource(source);
  const existing = state.skills.get(slug);
  if (existing && !request.overwrite) {
    throw new Error(`Le skill « ${slug} » est déjà installé. Activez « Écraser » pour le remplacer.`);
  }
  const name = request.name?.trim() || humanize(slug);
  const description = existing
    ? existing.meta.description
    : `Skill « ${name} » importé depuis ${source}.`;
  const main = mockMarkdown(slug, name, description, source);
  const files: Record<string, string> = {
    "SKILL.md": main,
    "references/guide.md": `# Guide de ${name}\n\nCe fichier de référence accompagne le skill \`${slug}\`.\n`,
  };
  if (!existing) {
    files["scripts/run.sh"] = `#!/usr/bin/env bash\necho "Exécution de ${slug}"\n`;
  } else {
    files["references/guide.md"] = existing.files["references/guide.md"] ?? files["references/guide.md"];
    for (const [key, value] of Object.entries(existing.files)) {
      if (key !== "SKILL.md") files[key] = value;
    }
    files["SKILL.md"] = main;
  }
  const record = mockRegisterSkill(state, slug, name, description, source, files);
  return {
    slug,
    name,
    description,
    filesCount: record.meta.files.length,
    path: record.meta.path,
    overwritten: Boolean(existing),
  };
}

function mockUninstallImpl(state: MockState, skill: string): UninstallResult {
  if (!state.skills.has(skill)) throw new Error(`Skill introuvable : ${skill}`);
  state.skills.delete(skill);
  state.status.skillsCount = state.skills.size;
  return { slug: skill, removed: true };
}

async function mockExecuteImpl(state: MockState, request: ExecuteRequest): Promise<ExecuteResult> {
  const started = performance.now();
  const worker = new Worker(new URL("./previewWorker.ts", import.meta.url), { type: "module" });
  const timeout = Math.min(30000, Math.max(100, request.timeoutMs ?? 5000));
  let timer: number | undefined;
  try {
    return await new Promise<ExecuteResult>((resolve, reject) => {
      timer = window.setTimeout(() => reject(new Error(`Délai dépassé (${timeout} ms).`)), timeout);
      worker.onmessage = (e: MessageEvent<ExecuteResult>) => resolve(e.data);
      worker.onerror = (e) => reject(new Error(e.message));
      worker.postMessage({ state: { skills: state.skills }, request });
    });
  } catch (e) {
    return { ok: false, result: null, logs: [], durationMs: Math.round(performance.now() - started), error: errorMessage(e) };
  } finally {
    worker.terminate();
    window.clearTimeout(timer);
  }
}

function mockInstallMcpImpl(state: MockState, harnessId: string, transport: McpTransport): McpInstallResult {
  const harness = state.harnesses.find((h) => h.id === harnessId);
  if (!harness) throw new Error(`Outil introuvable : ${harnessId}`);
  if (!harness.mcpConfigPath) {
    return {
      harnessId,
      harnessName: harness.name,
      configPath: "",
      backupPath: null,
      installed: false,
      transport,
      message: "Aucun fichier de configuration MCP pour cet outil.",
    };
  }
  const backupPath = harness.mcpInstalled ? `${harness.mcpConfigPath}.skeel.bak` : null;
  harness.detected = true;
  harness.mcpInstalled = true;
  harness.mcpTransport = transport;
  return {
    harnessId,
    harnessName: harness.name,
    configPath: harness.mcpConfigPath,
    backupPath,
    installed: true,
    transport,
    message: `MCP Skeel installé (${transport === "http" ? "HTTP local" : "Stdio"}).`,
  };
}

function mockUninstallMcpImpl(state: MockState, harnessId: string): McpInstallResult {
  const harness = state.harnesses.find((h) => h.id === harnessId);
  if (!harness) throw new Error(`Outil introuvable : ${harnessId}`);
  const previous = harness.mcpTransport ?? state.settings.preferredTransport;
  const backupPath = harness.mcpInstalled ? `${harness.mcpConfigPath}.skeel.bak` : null;
  harness.mcpInstalled = false;
  harness.mcpTransport = null;
  return {
    harnessId,
    harnessName: harness.name,
    configPath: harness.mcpConfigPath,
    backupPath,
    installed: false,
    transport: previous,
    message: "MCP Skeel retiré de la configuration de l'outil.",
  };
}

function mockImportImpl(state: MockState, request: ImportRequest): ImportReport {
  const report: ImportReport = {
    importedCount: 0,
    deletedCount: 0,
    skippedCount: 0,
    errorCount: 0,
    items: [],
  };
  for (const sourcePath of new Set(request.skillPaths)) {
    let harness: HarnessStatus | undefined;
    let discovered: HarnessStatus["discoveredSkills"][number] | undefined;
    for (const h of state.harnesses) {
      const match = h.discoveredSkills.find((s) => s.sourcePath === sourcePath);
      if (match) {
        harness = h;
        discovered = match;
        break;
      }
    }
    if (!harness || !discovered) {
      report.errorCount += 1;
      report.items.push({
        sourcePath,
        slug: null,
        status: "error",
        deletedSource: false,
        message: "Skill découvert introuvable (rescannez puis réessayez).",
      });
      continue;
    }
    const slug = discovered.slug;
    const exists = state.skills.has(slug);
    if (exists && !request.overwrite) {
      report.skippedCount += 1;
      report.items.push({
        sourcePath,
        slug,
        status: "skipped",
        deletedSource: false,
        message: "Déjà présent dans le store (écrasement désactivé).",
      });
      continue;
    }
    try {
      const description = discovered.description || `Skill importé depuis ${discovered.harnessName}.`;
      const main = mockMarkdown(slug, discovered.name, description, discovered.sourcePath);
      const files: Record<string, string> = { "SKILL.md": main };
      if (exists) {
        const previous = state.skills.get(slug);
        if (previous) {
          for (const [key, value] of Object.entries(previous.files)) {
            if (key !== "SKILL.md") files[key] = value;
          }
        }
      } else {
        files["references/notes.md"] = `# Notes\n\nImporté automatiquement depuis ${discovered.harnessName}.\n`;
      }
      mockRegisterSkill(state, slug, discovered.name, description, discovered.sourcePath, demoFiles[slug] ?? files);
      report.importedCount += 1;

      let deletedSource = false;
      if (request.deleteSources) {
        deletedSource = true;
        report.deletedCount += 1;
        harness.discoveredSkills = harness.discoveredSkills.filter((s) => s.sourcePath !== sourcePath);
      } else {
        discovered.alreadyInStore = true;
        for (const h of state.harnesses) {
          for (const s of h.discoveredSkills) {
            if (s.slug === slug) s.alreadyInStore = true;
          }
        }
      }
      report.items.push({
        sourcePath,
        slug,
        status: "imported",
        deletedSource,
        message: deletedSource
          ? `Importé dans le store, source supprimée.`
          : exists
            ? "Skill mis à jour dans le store."
            : "Importé dans le store.",
      });
    } catch (err) {
      report.errorCount += 1;
      report.items.push({
        sourcePath,
        slug,
        status: "error",
        deletedSource: false,
        message: errorMessage(err),
      });
    }
  }
  state.status.skillsCount = state.skills.size;
  return report;
}

/* -------------------------------------------------------------------------- */
/*                              API publique                                  */
/* -------------------------------------------------------------------------- */

export async function getTokenMetrics(summaryOnly = false): Promise<TokenMetrics> {
  if (isTauriRuntime()) return invoke<TokenMetrics>("get_token_metrics", {summaryOnly});
  const state = getMock();
  return { ...state.metrics, storeFullLoadTokens: fullLoad(state.skills.values()) };
}

export async function resetTokenMetrics(): Promise<TokenMetrics> {
  if (isTauriRuntime()) return invoke<TokenMetrics>("reset_token_metrics");
  const state = getMock();
  state.metrics = emptyMetrics();
  state.status.toolCallsCount = 0;
  savePreview(state);
  return getTokenMetrics();
}

export async function estimateOnboardingSavings(slugs?: string[]): Promise<OnboardingSavingsEstimate> {
  if (isTauriRuntime()) return invoke<OnboardingSavingsEstimate>("estimate_onboarding_savings", { slugs });
  const state = getMock();
  const selected = new Set(slugs?.length ? slugs : state.skills.keys());
  const records = [...state.skills.values()].filter(({ meta }) => selected.has(meta.slug));
  const example = records.sort((a, b) => estimateTokens(b.files["SKILL.md"]) - estimateTokens(a.files["SKILL.md"]))[0];
  const fullLoadTokens = fullLoad(records);
  const index = mockSearchImpl(state, "").filter((hit) => selected.has(hit.slug));
  const filteredTokens = example ? estimateTokens(example.files["SKILL.md"])
    + estimateTokens(JSON.stringify(index.map(({slug,name,description,tags}) => {
      const excerpt = [...description.trim().replace(/\s+/g," ")];
      return { slug, ...(excerpt.length ? { description: excerpt.slice(0,144).join("") + (excerpt.length > 144 ? "…" : "") } : name!==slug ? {name} : {}),
        ...(tags.length ? {tags} : {}) };
    }))) : 0;
  const savedTokens = Math.max(0, fullLoadTokens - filteredTokens);
  return {
    skillsCount: records.length, fullLoadTokens, filteredTokens, savedTokens,
    savingsPercent: fullLoadTokens ? 100 * savedTokens / fullLoadTokens : 0,
    exampleSlug: example?.meta.slug ?? null, exampleName: example?.meta.name ?? null,
    estimationMethod: state.metrics.estimationMethod,
  };
}

export async function getServerStatus(): Promise<ServerStatus> {
  if (!isTauriRuntime()) return clone(getMock().status);
  return call<ServerStatus>("get_server_status");
}

export async function getSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) return clone(getMock().settings);
  return call<AppSettings>("get_settings");
}

export async function saveSettings(settings: AppSettings): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const port = Math.round(Number(settings.port));
    if (!Number.isFinite(port) || port < 1024 || port > 65535) {
      throw new Error("Le port doit être un nombre compris entre 1024 et 65535.");
    }
    state.settings = {
      ...settings,
      port,
      httpReadOnly: settings.httpReadOnly ?? false,
      preferredTransport: settings.preferredTransport === "http" ? "http" : "stdio",
      customScanDirs: [...(settings.customScanDirs ?? [])],
      language: settings.language,
      onboardingCompleted: settings.onboardingCompleted,
      syncHarnessSkills: settings.syncHarnessSkills ?? false,
      updateChannel: settings.updateChannel ?? "stable",
      checkAppUpdates: settings.checkAppUpdates ?? true,
      checkSkillUpdates: settings.checkSkillUpdates ?? true,
      deleteSourcesOnImport: settings.deleteSourcesOnImport,
    };
    state.status.port = port;
    state.status.httpUrl = `http://127.0.0.1:${port}/mcp`;
    savePreview(state);
    return clone(state.settings);
  }
  return call<AppSettings>("save_settings", { settings });
}

export async function listSkills(): Promise<SkillMeta[]> {
  if (!isTauriRuntime()) {
    const state = getMock();
    return Array.from(state.skills.values())
      .map((r) => ({...clone(r.meta), estimatedTokens: estimateTokens(r.files["SKILL.md"])}))
      .sort((a, b) => a.name.localeCompare(b.name, "fr"));
  }
  return call<SkillMeta[]>("list_skills");
}

export async function searchSkills(query: string, limit?: number, tag?: string): Promise<SkillSearchResult[]> {
  if (!isTauriRuntime()) {
    return clone(mockSearchImpl(getMock(), query, limit, tag));
  }
  return call<SkillSearchResult[]>("search_skills", { query, limit, tag });
}

export async function resolveSkills(queries: string[], auto: boolean, project?: string): Promise<string[]> {
  if (isTauriRuntime()) return call<string[]>("resolve_skills", { queries, auto, project });
  // Browser fixtures have no local ranking model. Never simulate confident loading.
  const state = getMock();
  const files = new Map<string, string>();
  const matches = queries.map(q => {
    const exact = [...state.skills.values()].filter(({ meta }) =>
      [meta.slug, meta.name].some(v => v.toLowerCase() === q.toLowerCase()));
    if (exact.length === 1) {
      const slug = exact[0].meta.slug;
      files.set(slug, mockReadImpl(state, slug).content);
      return slug;
    }
    const rows = exact.length ? exact.map(r => r.meta) : mockSearchImpl(state, q, 5);
    return rows.length ? rows.map(({ slug, description }) => ({ slug, description })) : null;
  });
  if (queries.length === 1) return files.size ? [...files.values()] : [matches[0] ? JSON.stringify(matches[0]) : "No match. Retry only with new details."];
  return [JSON.stringify({ matches, files: [...files.keys()] }), ...files.values()];
}

export async function readSkillFile(skill: string, path?: string): Promise<SkillReadResult> {
  if (!isTauriRuntime()) {
    return clone(mockReadImpl(getMock(), skill, path));
  }
  return call<SkillReadResult>("read_skill_file", { skill, path });
}

export async function installSkill(request: InstallRequest): Promise<InstallResult> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const result = mockInstallImpl(state, request);
    savePreview(state);
    return clone(result);
  }
  return call<InstallResult>("install_skill", { request });
}

export async function uninstallSkill(skill: string): Promise<UninstallResult> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const result = mockUninstallImpl(state, skill);
    savePreview(state);
    return clone(result);
  }
  return call<UninstallResult>("uninstall_skill", { skill });
}

export async function executeCode(request: ExecuteRequest): Promise<ExecuteResult> {
  if (!isTauriRuntime()) return clone(await mockExecuteImpl(getMock(), request));
  return call<ExecuteResult>("execute_code", { request });
}

export async function scanHarnesses(extraDirs?: string[]): Promise<HarnessStatus[]> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const dirs = [...new Set([...state.settings.customScanDirs, ...(extraDirs ?? [])])];
    const previous = new Map(state.harnesses.map((h) => [h.id, h]));
    state.harnesses = buildMockHarnesses(dirs).map((h) => {
      const prev = previous.get(h.id);
      if (!prev) return h;
      const prevByPath = new Map(prev.discoveredSkills.map((s) => [s.sourcePath, s]));
      return {
        ...h,
        detected: h.detected || prev.detected,
        mcpInstalled: prev.mcpInstalled,
        mcpTransport: prev.mcpTransport,
        discoveredSkills: h.discoveredSkills
          .filter((s) => prevByPath.has(s.sourcePath) ||
            (h.id === "workspace-custom" && !prev.skillsDirs.some((dir) => s.sourcePath.startsWith(`${dir}\\`))))
          .map((s) => ({
            ...s,
            alreadyInStore: prevByPath.get(s.sourcePath)?.alreadyInStore ?? s.alreadyInStore,
          })),
      };
    });
    for (const harness of state.harnesses) {
      for (const source of harness.discoveredSkills) source.alreadyInStore = state.skills.has(source.slug);
    }
    savePreview(state);
    return clone(state.harnesses);
  }
  return call<HarnessStatus[]>("scan_harnesses", { extraDirs });
}

export async function importSkills(request: ImportRequest): Promise<ImportReport> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const result = mockImportImpl(state, request);
    savePreview(state);
    return clone(result);
  }
  return call<ImportReport>("import_skills", { request });
}

export async function installMcp(harnessId: string, transport: McpTransport): Promise<McpInstallResult> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const result = mockInstallMcpImpl(state, harnessId, transport);
    savePreview(state);
    return clone(result);
  }
  return call<McpInstallResult>("install_mcp", { harnessId, transport });
}

export async function uninstallMcp(harnessId: string): Promise<McpInstallResult> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const result = mockUninstallMcpImpl(state, harnessId);
    savePreview(state);
    return clone(result);
  }
  return call<McpInstallResult>("uninstall_mcp", { harnessId });
}

export async function installMcpAll(transport: McpTransport): Promise<McpInstallResult[]> {
  if (!isTauriRuntime()) {
    const state = getMock();
    const results: McpInstallResult[] = [];
    for (const harness of state.harnesses) {
      if (harness.detected && harness.mcpConfigPath) {
        results.push(mockInstallMcpImpl(state, harness.id, transport));
      }
    }
    savePreview(state);
    return clone(results);
  }
  return call<McpInstallResult[]>("install_mcp_all", { transport });
}

export async function getAutostartEnabled(): Promise<boolean> {
  if (!isTauriRuntime()) return getMock().autostart;
  try {
    return await invoke<boolean>("get_autostart_enabled");
  } catch {
    try {
      return await isEnabled();
    } catch (err) {
      throw new Error(errorMessage(err));
    }
  }
}

export async function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) {
    const state = getMock();
    state.autostart = enabled;
    state.status.autostartEnabled = enabled;
    savePreview(state);
    return enabled;
  }
  try {
    return await invoke<boolean>("set_autostart_enabled", { enabled });
  } catch {
    try {
      if (enabled) await enable();
      else await disable();
      try {
        return await isEnabled();
      } catch {
        return enabled;
      }
    } catch (err) {
      throw new Error(errorMessage(err));
    }
  }
}

export async function pickSkillFile(): Promise<string | null> {
  if (!isTauriRuntime()) return "C:\\Users\\demo\\Downloads\\mon-skill.md";
  try {
    const selected = (await open({
      multiple: false,
      filters: [{ name: "Skill (.md, .zip)", extensions: ["md", "zip"] }],
    })) as string | string[] | null;
    if (Array.isArray(selected)) return selected[0] ?? null;
    return selected ?? null;
  } catch (err) {
    throw new Error(errorMessage(err));
  }
}

export async function pickDirectory(): Promise<string | null> {
  if (!isTauriRuntime()) return "C:\\Users\\demo\\projets\\mon-projet";
  try {
    const selected = (await open({
      directory: true,
      multiple: false,
    })) as string | string[] | null;
    if (Array.isArray(selected)) return selected[0] ?? null;
    return selected ?? null;
  } catch (err) {
    throw new Error(errorMessage(err));
  }
}
