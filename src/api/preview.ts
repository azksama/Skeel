import type { ExecuteRequest, ExecuteResult, SkillMeta, SkillReadResult, SkillSearchResult } from "../types";

export interface MockSkillRecord {
  meta: SkillMeta;
  files: Record<string, string>;
}

export interface PreviewLibrary {
  skills: Map<string, MockSkillRecord>;
}

export function mockSearchImpl(state: PreviewLibrary, query: string, limit?: number, tag?: string): SkillSearchResult[] {
  const tokens = query
    .toLowerCase()
    .split(/\s+/)
    .map((t) => t.trim())
    .filter(Boolean);
  const normalizedTag = tag?.trim().toLowerCase() ?? "";
  const rows: SkillSearchResult[] = [];

  for (const record of state.skills.values()) {
    const { meta } = record;
    if (normalizedTag && !meta.tags.some((t) => t.toLowerCase() === normalizedTag)) continue;
    const haystackName = `${meta.slug} ${meta.name}`.toLowerCase();
    const haystackDescription = meta.description.toLowerCase();
    const haystackTags = meta.tags.join(" ").toLowerCase();
    const content = Object.values(record.files).join("\n").toLowerCase();

    let score = 0;
    if (tokens.length === 0) {
      score = 1;
    } else {
      for (const token of tokens) {
        if (haystackName.includes(token)) score += 6;
        if (haystackTags.includes(token)) score += 3;
        if (haystackDescription.includes(token)) score += 2;
        if (content.includes(token)) score += 1;
      }
      if (score === 0) continue;
    }

    let snippet = meta.description;
    if (tokens.length > 0) {
      const main = record.files["SKILL.md"] ?? "";
      const lower = main.toLowerCase();
      const firstToken = tokens.find((t) => lower.includes(t));
      if (firstToken) {
        const idx = lower.indexOf(firstToken);
        const start = Math.max(0, idx - 60);
        const excerpt = main.slice(start, start + 180).replace(/\s+/g, " ").trim();
        snippet = `${start > 0 ? "…" : ""}${excerpt}${start + 180 < main.length ? "…" : ""}`;
      }
    }

    rows.push({
      slug: meta.slug,
      name: meta.name,
      description: meta.description,
      tags: meta.tags,
      score: Math.round(score * 100) / 100,
      snippet,
      files: meta.files,
      scripts: meta.scripts,
    });
  }

  rows.sort((a, b) => b.score - a.score || a.name.localeCompare(b.name, "fr"));
  return rows.slice(0, limit);
}

function mockSkill(state: PreviewLibrary, skill: string): MockSkillRecord {
  const record = state.skills.get(skill);
  if (!record) throw new Error(`Skill introuvable : ${skill}`);
  return record;
}

function mockRelativePath(path: string): string {
  const normalized = path.trim().replace(/\\/g, "/");
  const parts = normalized.split("/").filter((part) => part && part !== ".");
  if (
    !parts.length ||
    normalized.startsWith("/") ||
    normalized[1] === ":" ||
    normalized.includes("\0") ||
    parts.includes("..")
  ) {
    throw new Error("Chemin relatif invalide.");
  }
  return parts.join("/");
}

export function mockReadImpl(state: PreviewLibrary, skill: string, path?: string): SkillReadResult {
  const record = mockSkill(state, skill);
  const requested = mockRelativePath(path?.trim() || "SKILL.md");
  const content = record.files[requested];
  if (typeof content !== "string") throw new Error(`Fichier introuvable dans « ${skill} » : ${requested}`);
  return { skill, path: requested, content, estimatedTokens: Math.ceil(Array.from(content).length / 4), sizeBytes: new TextEncoder().encode(content).length };
}

function mockToolApi(state: PreviewLibrary) {
  return {
    search: (query: string, limit?: number, tag?: string) => {
      const n = Number(limit);
      const max = Number.isFinite(n) && n > 0 ? Math.min(500, Math.trunc(n)) : undefined;
      return structuredClone(mockSearchImpl(state, String(query ?? ""), max, String(tag ?? "")));
    },
    read: (skill: string, path?: string) => mockReadImpl(state, skill, path).content,
    list: () => Array.from(state.skills.keys()).sort(),
    listFiles: (skill: string) => Object.keys(mockSkill(state, skill).files).sort(),
    runScript: (skill: string, scriptPath: string, args?: string[]) => {
      const record = mockSkill(state, skill);
      const path = mockRelativePath(scriptPath).replace(/^scripts\//, "");
      if (!record.meta.scripts.includes(`scripts/${path}`)) {
        throw new Error(`Script introuvable : ${path}`);
      }
      const values = args == null ? [] : Array.isArray(args) ? args : [args];
      const command = [`scripts/${path}`, ...values.slice(0, 1000)].join(" ");
      return { ok: true, exitCode: 0, stdout: `[Simulation] ${command}\n`, stderr: "" };
    },
  };
}

export async function executePreview(state: PreviewLibrary, request: ExecuteRequest): Promise<ExecuteResult> {
  const started = performance.now();
  const logs: string[] = [];
  const formatLog = (arg: unknown): string => {
    if (typeof arg === "string") return arg;
    if (arg instanceof Error) return arg.message;
    try {
      return JSON.stringify(arg) ?? String(arg);
    } catch {
      return String(arg);
    }
  };
  const log = (...args: unknown[]) => {
    if (logs.length < 500) logs.push(args.map(formatLog).join(" "));
  };
  const shimConsole = { log, info: log, warn: log, error: log };
  try {
    if (!request.code.trim()) throw new Error("Code vide");
    // Aperçu navigateur uniquement. Garder la valeur de la dernière expression, même multiligne.
    const factory = new Function("skills", "console", "SKILL", "source", '"use strict"; return eval(source);');
    const raw: unknown = await factory(mockToolApi(state), shimConsole, request.skill ?? null, request.code);
    let result: unknown = null;
    try {
      result = raw === undefined ? null : JSON.parse(JSON.stringify(raw));
    } catch {
      result = String(raw);
    }
    return {
      ok: true,
      result,
      logs,
      durationMs: Math.round(performance.now() - started),
      error: null,
    };
  } catch (err) {
    return {
      ok: false,
      result: null,
      logs,
      durationMs: Math.round(performance.now() - started),
      error: err instanceof Error ? err.message : String(err),
    };
  }
}
