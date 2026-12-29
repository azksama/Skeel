import type { McpTransport } from "../types";

export function errorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === "string") return err;
  if (err && typeof err === "object") {
    const maybe = err as { message?: unknown; error?: unknown };
    if (typeof maybe.message === "string" && maybe.message) return maybe.message;
    if (typeof maybe.error === "string" && maybe.error) return maybe.error;
    try {
      return JSON.stringify(err);
    } catch {
      return String(err);
    }
  }
  return String(err ?? "Erreur inconnue");
}

export function platformLabel(platform: string | null | undefined): string {
  const p = (platform ?? "").toLowerCase();
  if (p.startsWith("win")) return "Windows";
  if (p.includes("mac") || p.includes("darwin") || p.includes("osx")) return "macOS";
  if (p.includes("linux")) return "Linux";
  return platform ? platform : "Système";
}

export function formatBytes(bytes: number, language: "fr" | "en" = "fr"): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return language === "fr" ? "0 o" : "0 B";
  const units = language === "fr" ? ["o", "Ko", "Mo", "Go"] : ["B", "KB", "MB", "GB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  const rounded = index === 0 || value >= 10 ? Math.round(value) : value.toLocaleString(language, { maximumFractionDigits: 1 });
  return `${rounded} ${units[index]}`;
}

export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms)) return "—";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(2)} s`;
}

export function formatMcpFormat(format: string): string {
  const f = (format ?? "").toLowerCase().trim();
  if (f === "json") return "JSON";
  if (f === "toml") return "TOML";
  if (f === "t3code") return "T3 Code JSON";
  if (f === "zed") return "Zed JSON";
  if (f === "amp") return "Amp JSON";
  if (f === "vscode") return "VS Code JSON";
  if (f === "windsurf") return "Windsurf JSON";
  if (f === "none") return "Skills uniquement";
  if (f.includes("opencode")) return "OpenCode";
  return format ? format.toUpperCase() : "Config";
}

export function transportLabel(transport: McpTransport | null | undefined): string {
  if (transport === "http") return "HTTP";
  if (transport === "stdio") return "Stdio";
  return "—";
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fallback ci-dessous
  }
  try {
    if (typeof document === "undefined") return false;
    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "true");
    textarea.style.position = "fixed";
    textarea.style.top = "-1000px";
    textarea.style.opacity = "0";
    (document.querySelector("dialog[open]") ?? document.body).appendChild(textarea);
    textarea.select();
    const ok = document.execCommand("copy");
    textarea.remove();
    return ok;
  } catch {
    return false;
  }
}

export function prettyJson(value: unknown): string {
  if (value === undefined) return "undefined";
  try {
    return JSON.stringify(value, null, 2) ?? String(value);
  } catch {
    return String(value);
  }
}
