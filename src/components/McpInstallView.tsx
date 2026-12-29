import { useEffect, useState } from "react";
import { Check, ChevronDown, Plus, Trash2 } from "lucide-react";
import { installMcp, installMcpAll, uninstallMcp } from "../api/tauri";
import { errorMessage, formatMcpFormat, transportLabel } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { mcpInstructions } from "../lib/mcpInstructions";
import { displayPath, editorName, useWorkspace } from "../lib/workspace";
import type { HarnessStatus, McpInstallResult } from "../types";
import { Choices, CopyButton, SearchBox, Transport } from "./ui";

import EditorIcon from "./EditorIcon";

type Filter = "detected" | "others";
type Instruction = "prompt" | "t3Prompt" | "manual";

function formatTag(editor: HarnessStatus) {
  if (editor.mcpConfigFormat === "t3code") return "T3";
  if (editor.mcpConfigPath.endsWith(".json")) return "JSON";
  return formatMcpFormat(editor.mcpConfigFormat);
}

export default function McpInstallView() {
  const { t, language } = useI18n();
  const { editors, settings, status, refresh, notify } = useWorkspace();
  const detected = editors.filter((h) => h.detected);
  const connected = detected.filter((h) => h.mcpInstalled).length;
  const [filter, setFilter] = useState<Filter>("detected");
  const [query, setQuery] = useState("");
  const [transport, setTransport] = useState(settings.preferredTransport);
  useEffect(() => setTransport(settings.preferredTransport), [settings.preferredTransport]);
  const [instruction, setInstruction] = useState<Instruction>("prompt");
  const [busy, setBusy] = useState(false);
  const [results, setResults] = useState<McpInstallResult[]>([]);
  const [expanded, setExpanded] = useState("");
  const instructions = mcpInstructions(status, transport, language);
  const text = instruction === "manual" ? instructions.json + "\n\n" + instructions.cli : instructions[instruction];
  const visible = editors.filter((e) => e.detected === (filter === "detected")
    && [e.name, e.mcpConfigPath, e.id].join(" ").toLowerCase().includes(query.trim().toLowerCase()));

  async function apply(editor?: HarnessStatus, remove = false) {
    setBusy(true);
    setResults([]);
    try {
      const outcomes = editor
        ? [await (remove ? uninstallMcp(editor.id) : installMcp(editor.id, transport))]
        : await installMcpAll(transport);
      setResults(outcomes);
      setExpanded("");
      if (!remove && outcomes.some((r) => r.installed)) setFilter("detected");
      await refresh();
    } catch (e) {
      notify(errorMessage(e), true);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="split">
      <aside className="rail editor-rail">
        <h2>{t("Configurer le serveur MCP", "Configure the MCP server")}</h2>
        <Transport value={transport} onChange={setTransport} disabled={busy} />
        <p>{transport === "stdio" ? t("Chaque éditeur lance Skeel à la demande.", "Each editor starts Skeel on demand.")
          : t("Gardez Skeel ouvert pour utiliser le serveur HTTP.", "Keep Skeel open to use the HTTP server.")}<br />
          {t("Relancez les éditeurs ouverts après l’installation.", "Restart open editors after installation.")}</p>
        <button type="button" className="btn primary" disabled={busy || !detected.length} onClick={() => void apply()}>
          {t("Installer sur les éditeurs détectés", "Install on detected editors")}
        </button>
        <p className="backup-note">{t("Sauvegarde des configurations existantes", "Existing configurations backed up to")} · <code>.skeel.bak</code></p>
        <hr />
        <h3>{t("Instructions pour votre agent IA", "Instructions for your AI agent")}</h3>
        <Choices<Instruction> variant="tabs" label={t("Instructions", "Instructions")} value={instruction}
          options={[["prompt", t("Prompt complet", "Full prompt")], ["t3Prompt", "T3 Code"], ["manual", "JSON / CLI"]]}
          onChange={setInstruction} />
        <pre className="instructions" tabIndex={0} key={instruction + transport}>{text}</pre>
        {instruction === "manual" ? (
          <div className="actions">
            <CopyButton value={instructions.json} label={t("Copier JSON", "Copy JSON")} />
            <CopyButton value={instructions.cli} label={t("Copier CLI", "Copy CLI")} />
          </div>
        ) : <CopyButton value={text} label={t("Copier le prompt", "Copy prompt")} />}
      </aside>

      <section className="reading editors">
        <header className="row">
          <h2>{t("Éditeurs", "Editors")}</h2>
          <SearchBox placeholder={t("Rechercher un éditeur", "Search editors")} value={query} onChange={setQuery} />
        </header>
        <div className="row editor-filter">
          <Choices<Filter> label={t("Détection", "Detection")} value={filter}
            options={[["detected", t("Détectés", "Detected") + ` (${detected.length})`],
              ["others", t("Tous les autres", "All others") + ` (${editors.length - detected.length})`]]}
            onChange={(v) => { setFilter(v); setExpanded(""); }} />
          <small>{connected}/{detected.length} {t("connectés", "connected")}</small>
        </div>
        {results.length > 0 && <details className="report" open={results.some((r) => !r.installed)}>
          <summary>{results.length === 1 ? errorMessage(results[0].message)
            : t("Configurations installées", "Installed configurations") + ` · ${results.filter((r) => r.installed).length}/${results.length}`}</summary>
          {results.map((r) => (
            <div key={r.harnessId}>
              <strong>{r.harnessName}</strong> · {errorMessage(r.message)}
              <code>{r.backupPath ?? r.configPath}</code>
            </div>
          ))}
        </details>}
        {visible.length === 0 && <p className="empty-note">{t("Aucun éditeur dans cette liste.", "No editors in this list.")}</p>}
        {visible.map((h) => {
          const open = expanded === h.id;
          return (
            <section className="editor-item" key={h.id}>
              <div className="editor-row">
                <span className={h.mcpInstalled ? "dot active" : "dot"} />
                <EditorIcon id={h.id} />
                <strong className="ellipsis" title={h.name}>{editorName(h)}</strong>
                <code className="ellipsis" title={h.mcpConfigPath}>{displayPath(h.mcpConfigPath)}</code>
                <span className="tag" title={formatMcpFormat(h.mcpConfigFormat)}>{formatTag(h)}</span>
                {h.mcpInstalled ? (
                  <button type="button" className="text-button" aria-expanded={open} title={transportLabel(h.mcpTransport)}
                    onClick={() => setExpanded(open ? "" : h.id)}>
                    <Check size={14} />{t("Installé", "Installed")}<ChevronDown size={13} />
                  </button>
                ) : (
                  <button type="button" className="text-button" disabled={busy} onClick={() => void apply(h)}>
                    <Plus size={14} />{t("Installer", "Install")}
                  </button>
                )}
              </div>
              {open && <div className="editor-actions">
                <code>{h.mcpConfigPath}</code>
                <div className="row">
                  <span>{transportLabel(h.mcpTransport)}</span>
                  <button type="button" className="btn" disabled={busy} onClick={() => void apply(h)}>
                    {t("Réinstaller", "Reinstall")}
                  </button>
                  <button type="button" className="text-button destructive" disabled={busy} onClick={() => void apply(h, true)}>
                    <Trash2 size={15} />{t("Désinstaller", "Uninstall")}
                  </button>
                </div>
              </div>}
            </section>
          );
        })}
      </section>
    </div>
  );
}
