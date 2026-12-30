import type { McpTransport, ServerStatus } from "../types";
import type { Language } from "./i18n";

// Les guillemets JSON ne protègent pas les variables du shell ($, backticks…).
function shellArgument(value: string, windows: boolean): string {
  if (/^[A-Za-z0-9_./:-]+$/.test(value)) return value;
  return "'" + value.replace(/'/g, windows ? "''" : "'\\''") + "'";
}

export function stdioLine(status: ServerStatus): string {
  const windows = /^win/i.test(status.platform);
  const values = [status.stdioCommand, ...status.stdioArgs].map((arg) => shellArgument(arg, windows));
  return (windows && values[0].startsWith("'") ? "& " : "") + values.join(" ");
}

export function mcpInstructions(status: ServerStatus, transport: McpTransport, language: Language = "fr") {
  const { stdioCommand: command, stdioArgs: args, httpUrl: url } = status;
  const windows = /^win/i.test(status.platform);
  const shell = windows ? "PowerShell" : "shell POSIX";
  const stdio = { command, args };
  const http = { url };
  const local = transport === "stdio";
  const server = local ? stdio : http;
  const label = local ? "Stdio" : language === "fr" ? "HTTP local" : "local HTTP";
  const cliArgs = (local ? [command, ...args] : [url])
    .map((arg) => shellArgument(arg, windows))
    .join(" ");
  const cli = `claude mcp add --scope user --transport ${transport} skeel ${local ? "-- " : ""}${cliArgs}`;
  const json = { mcpServers: { skeel: server } };
  // L'outil T3 reçoit un objet plat. Le client gère lui-même sa sérialisation sur disque.
  const t3 = { name: "skeel", server: { enabled: true, ...server } };
  const codex = local
    ? `command = ${JSON.stringify(command)}\nargs = ${JSON.stringify(args)}`
    : `url = ${JSON.stringify(url)}`;
  const zed = local ? { source: "custom", ...stdio, env: {} } : { source: "custom", ...http };
  const openCode = local ? { type: "local", command: [command, ...args] } : { type: "remote", url };
  // A blank, unbounded search sends the whole catalog to the model.
  const probe = JSON.stringify({ limit: 1, budget: 24 });
  if (language !== "fr") {
    const check = `Reload MCP if needed. Verify search and read via tools/list, then ping if available. Only if the client exposes tools alone, call search with ${probe}. An empty list is valid. Report status or the exact error. Do not install or remove skills.`;
    const t3Prompt = [
      `Configure the skeel MCP server in T3 Code over ${label}. ${local ? "" : "Keep Skeel open. "}Use t3_mcp_server_update with these parameters. Do not edit settings.json directly.`,
      JSON.stringify(t3, null, 2),
      check,
    ].join("\n\n");
    const prompt = [
      `Connect the skeel MCP server over ${label} only in your current client. Preserve other servers and settings. Back up files before editing. Update any existing skeel entry in place.`,
      `Stdio launches Skeel on demand with ${JSON.stringify(stdio)}. HTTP requires Skeel to stay open at ${url}. Register only one transport.`,
      `• T3 Code — Call t3_mcp_server_update with ${JSON.stringify(t3)}. Do not edit settings.json directly.`,
      `• Claude Code — ${shell}\n${cli}`,
      `• Codex — ~/.codex/config.toml\n[mcp_servers.skeel]\n${codex}`,
      `• Zed — settings.json, context_servers.skeel = ${JSON.stringify(zed)}`,
      `• OpenCode — Add skeel under mcp (mcp.servers in v2) with ${JSON.stringify(openCode)}.`,
      `• VS Code — mcp.json, servers.skeel = ${JSON.stringify({ type: transport, ...server })}`,
      `• Amp — Add skeel under the literal key "amp.mcpServers" with ${JSON.stringify(server)}.`,
      `• Windsurf — mcpServers.skeel = ${JSON.stringify(local ? stdio : { serverUrl: url })}`,
      `• GitHub Copilot CLI — mcpServers.skeel = ${JSON.stringify({ type: local ? "local" : "http", ...server, tools: ["*"] })}`,
      ...(!local ? [
        `• Gemini CLI — ~/.gemini/settings.json, mcpServers.skeel = ${JSON.stringify({ httpUrl: url })}`,
        '• Cline, Roo Code, Kilo Code, Continue and Factory Droid — Set "type" in the skeel entry to "streamableHttp" for Cline, "http" for Factory Droid and "streamable-http" for the others.',
      ] : []),
      `• Cursor, Antigravity and other standard JSON clients — Merge ${JSON.stringify(json)} with existing mcpServers entries.`,
      check,
    ].join("\n");
    return { prompt, t3Prompt, json: JSON.stringify(json, null, 2), cli, shell };
  }
  const check = [
    "Recharge la connexion MCP si nécessaire. Vérifie search et read via tools/list, puis utilise ping si disponible.",
    `Si le client ne donne accès qu’aux outils, appelle search avec ${probe}. Une liste vide est valide. Indique le statut ou l’erreur exacte, sans installer ni supprimer de skill.`,
  ].join("\n");
  const t3Prompt = [
    `Configure le serveur MCP skeel dans T3 Code en ${label}. ${local ? "" : "Laisse Skeel ouvert. "}Utilise t3_mcp_server_update avec ces paramètres, sans modifier directement settings.json.`,
    JSON.stringify(t3, null, 2),
    check,
  ].join("\n\n");
  const prompt = [
    `Connecte le serveur MCP local « skeel » au seul client IA dans lequel tu travailles. Utilise ${label}. Conserve les autres serveurs et réglages. Sauvegarde le fichier avant toute modification manuelle.`,
    "",
    "Deux transports sont possibles. N’enregistre qu’une seule entrée skeel.",
    `• Stdio lance Skeel à la demande avec ${JSON.stringify(stdio)}.`,
    `• HTTP local utilise ${url} et exige que Skeel reste ouvert.`,
    "",
    `Applique uniquement la procédure de ton client pour ${label}. Si skeel existe, mets à jour son entrée sans créer de doublon.`,
    `• T3 Code — Appelle t3_mcp_server_update avec ${JSON.stringify(t3)}. Ne modifie pas directement settings.json.`,
    `• Claude Code — Exécute dans ${shell} la commande suivante.\n${cli}`,
    `• Codex — Dans ~/.codex/config.toml, renseigne la table suivante.\n[mcp_servers.skeel]\n${codex}`,
    `• Zed — Dans settings.json, ajoute sous context_servers la clé skeel avec ${JSON.stringify(zed)}.`,
    `• OpenCode — Ajoute skeel sous mcp (mcp.servers en v2) avec ${JSON.stringify(openCode)}.`,
    `• VS Code — Dans mcp.json, ajoute skeel sous servers avec ${JSON.stringify({ type: transport, ...server })}.`,
    `• Amp — Utilise la clé littérale "amp.mcpServers" et ajoute skeel avec ${JSON.stringify(server)}.`,
    `• Windsurf — Sous mcpServers, ajoute skeel avec ${JSON.stringify(local ? stdio : { serverUrl: url })}.`,
    `• GitHub Copilot CLI — Sous mcpServers, ajoute skeel avec ${JSON.stringify({ type: local ? "local" : "http", ...server, tools: ["*"] })}.`,
    ...(!local ? [
      `• Gemini CLI — Dans ~/.gemini/settings.json, ajoute sous mcpServers la clé skeel avec ${JSON.stringify({ httpUrl: url })}.`,
      '• Cline, Roo Code, Kilo Code, Continue et Factory Droid — Utilise le bloc JSON ci-dessous en ajoutant à skeel le champ "type" valant "streamableHttp" pour Cline, "http" pour Factory Droid et "streamable-http" pour les autres.',
    ] : []),
    `• Cursor, Antigravity et autres clients JSON standard — Fusionne ${JSON.stringify(json)} avec les entrées mcpServers existantes.`,
    "",
    check,
  ].join("\n");
  return { prompt, t3Prompt, json: JSON.stringify(json, null, 2), cli, shell };
}
