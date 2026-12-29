import type { McpTransport } from "../types";
import { translator, type Language } from "./i18n";

// Keep unrecognized diagnostics and user data intact. The same native operation can
// also be invoked outside the UI by an MCP client.
export function errorMessage(err: unknown): string {
  const raw = diagnostic(err);
  const language =
    typeof document === "undefined" ? "fr" : ((document.documentElement.lang || "fr") as Language);
  if (language === "fr") return raw;
  const t = translator(language);
  const status = raw.match(/ \(\d{3} [^()]+\)$/)?.[0] ?? "";
  const message = (status ? raw.slice(0, -status.length) : raw).replace(
    /^(?:Ressource introuvable|Opération non autorisée|Conflit|Argument invalide|Erreur interne) : /,
    "",
  );
  switch (message) {
    case "Connexion GitHub invalide ou expirée.":
      return t(message, "GitHub connection invalid or expired.") + status;
    case "Connectez-vous avec GitHub CLI ou utilisez un jeton.":
      return t(message, "Sign in with GitHub CLI or use a token.") + status;
    case "Gestionnaire d’identifiants Windows indisponible.":
      return t(message, "Windows Credential Manager is unavailable.") + status;
    case "Seuls les dépôts publics sont pris en charge.":
      return t(message, "Only public repositories are supported.") + status;
    case "Navigateur introuvable.":
      return t(message, "Browser not found.") + status;
    case "Dossier d’extension modifié. Vérifiez son contenu.":
      return t(message, "Extension folder modified. Check its contents.") + status;
    case "Impossible d’ouvrir GitHub.":
      return t(message, "Could not open GitHub.") + status;
    case "Import réussi.":
      return t(message, "Import successful.") + status;
    case "Importé, mais source non supprimée (lien symbolique)":
      return t(message, "Imported. The symbolic link was kept.") + status;
    case "Limite GitHub atteinte ou accès refusé. Réessayez plus tard.":
      return t(message, "GitHub rate limit reached or access denied. Try again later.") + status;
    case "Dépôt, version ou fichier introuvable sur GitHub.":
      return t(message, "GitHub could not find this repository, revision or file.") + status;
    case "Impossible de télécharger depuis GitHub.":
      return t(message, "Download from GitHub failed.") + status;
    case "Ce dépôt contient plusieurs skills. Choisissez le dossier du skill.":
      return t(message, "This repository contains several skills. Select a skill folder.") + status;
    case "Aucun SKILL.md dans ce dossier GitHub.":
      return t(message, "No SKILL.md in this GitHub folder.") + status;
    case "SKILL.md absent de cette version du dépôt.":
      return t(message, "This revision does not contain SKILL.md.") + status;
    case "Utilisez l’URL HTTPS du dépôt GitHub, du dossier ou du fichier SKILL.md.":
      return t(message, "Enter the HTTPS URL of a GitHub repository, folder or SKILL.md.") + status;
    case "Le contenu local a changé. Vérifiez à nouveau les versions.":
      return t(message, "Local files changed. Check for updates again.") + status;
    case "Une autre version est parue. Relancez la vérification.":
      return t(message, "A newer version is available. Check for updates again.") + status;
    case "Signature de mise à jour non valide.":
      return t(message, "Invalid update signature.") + status;
    case "L’empreinte SHA-256 du paquet ne correspond pas.":
      return t(message, "The package does not match its SHA-256 checksum.") + status;
    case "Le port doit être compris entre 1024 et 65535.":
      return t(message, "The port must be between 1024 and 65535.") + status;
    case "Relancez la recherche de mises à jour.":
      return t(message, "Check for updates again.") + status;
    case "Guide personnel existant conservé.":
      return t(message, "Your existing guide was kept.") + status;
    case "La copie locale a changé.":
      return t(message, "The local copy changed.") + status;
  }
  const duplicate = message.match(/^Skill déjà installé · (.+)$/);
  if (duplicate) return t("Skill déjà installé", "Skill already installed") + " · " + duplicate[1];
  const connection = message.match(
    /^Serveur MCP 'skeel' (installé pour|désinstallé de|non installé pour) (.+?)\.(?: Guide Skeel : (.*))?$/,
  );
  if (connection) {
    const params = { editor: connection[2] };
    const result =
      connection[1] === "installé pour"
        ? t("MCP installé pour {editor}.", "MCP installed for {editor}.", params)
        : connection[1] === "désinstallé de"
          ? t("MCP désinstallé de {editor}.", "MCP removed from {editor}.", params)
          : t("MCP non installé pour {editor}.", "MCP is not installed for {editor}.", params);
    return connection[3]
      ? result + " " + t("Guide des agents", "Agent guide") + " · " + errorMessage(connection[3])
      : result;
  }
  return raw;
}

function diagnostic(err: unknown): string {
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

export function formatBytes(bytes: number, language: string = "fr"): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return language === "fr" ? "0 o" : "0 B";
  const units = language === "fr" ? ["o", "Ko", "Mo", "Go"] : ["B", "KB", "MB", "GB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  const rounded =
    index === 0 || value >= 10
      ? Math.round(value)
      : value.toLocaleString(language, { maximumFractionDigits: 1 });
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
