import { useEffect, useRef, useState } from "react";
import { Play } from "lucide-react";
import { executeCode, installSkill, isTauriRuntime, readSkillFile, resolveSkills, searchSkills, uninstallSkill } from "../api/tauri";
import { errorMessage, formatDuration, prettyJson } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { skillFiles, useWorkspace } from "../lib/workspace";
import type { InstallRequest } from "../types";
import { InstallFields } from "./InstallSkill";
import { Checkbox } from "./Sources";
import { Choices, CopyButton } from "./ui";

const tools = ["search", "read", "resolve", "execute", "install", "uninstall"] as const;
type Tool = typeof tools[number];
type Output = { result: unknown; error?: string | null; duration: number; logs: string[] };
const signatures = [
  "skills.search(query, limit?, tag?)", "skills.read(skill, path?)", "skills.list()",
  "skills.listFiles(skill)", "skills.runScript(skill, scriptPath, args?)", "console.log(...args)",
];

function sample(slug: string, french: boolean) {
  return [
    french ? "// Examiner le skill sélectionné dans la bibliothèque" : "// Inspect the selected library skill",
    `const hits = skills.search(${JSON.stringify(slug)}, 1);`,
    "",
    `console.log("${french ? "Résultats" : "Results"}", hits.length);`,
    "",
    "hits.map(({ slug }) => {",
    "  const doc = skills.read(slug);",
    "  return {",
    "    slug,",
    `    ${french ? "fichiers" : "files"}: skills.listFiles(slug).length,`,
    `    ${french ? "titre" : "title"}: doc.match(/^# (.+)$/m)?.[1]`,
    "  };",
    "});",
  ].join("\n");
}

function CodeEditor({ code, onChange }: { code: string; onChange: (value: string) => void }) {
  const [offset, setOffset] = useState(0);
  const [line, setLine] = useState(1);
  return (
    <div className="code-editor">
      <div className="gutter" aria-hidden="true">
        <pre style={{ transform: `translateY(-${offset}px)` }}>
          {code.split("\n").map((_, i) => <span className={line === i ? "current" : ""} key={i}>{i + 1}</span>)}
        </pre>
      </div>
      <div className="current-line" aria-hidden="true" style={{ top: `calc(${line} * var(--line-height) - ${offset}px)` }} />
      <textarea aria-label="JavaScript" value={code} spellCheck={false} wrap="off"
        onChange={(e) => onChange(e.target.value)}
        onScroll={(e) => setOffset(e.currentTarget.scrollTop)}
        onSelect={(e) => setLine(code.slice(0, e.currentTarget.selectionStart).split("\n").length - 1)} />
    </div>
  );
}

export default function PlaygroundView() {
  const { t, count, language } = useI18n();
  const { skills, settings, selectedSlug, refresh, selectSkill } = useWorkspace();
  const initialSlug = skills.find((s) => s.slug === selectedSlug)?.slug ?? skills[0]?.slug ?? "";
  const [tool, setTool] = useState<Tool>("execute");
  const [code, setCode] = useState(() => sample(initialSlug, language === "fr"));
  const [timeout, setTimeoutMs] = useState("5000");
  const [query, setQuery] = useState("");
  const [requests, setRequests] = useState(initialSlug);
  const [auto, setAuto] = useState(false);
  const [project, setProject] = useState("");
  const intents = requests.split(/\r?\n/).map(s => s.trim()).filter(Boolean);
  const [limit, setLimit] = useState("");
  const [tag, setTag] = useState("");
  const [slug, setSlug] = useState(initialSlug);
  const [path, setPath] = useState("");
  const [install, setInstall] = useState<InstallRequest>({ source: "" });
  const [confirmed, setConfirmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  const [outputs, setOutputs] = useState<Partial<Record<Tool, Output>>>({});
  const output = outputs[tool];
  const result = output ? output.error ?? prettyJson(output.result) : "";
  const active = skills.find((s) => s.slug === slug);
  const disabled = busy || (tool === "resolve" && (!intents.length || intents.length > 8 || intents.some(q => Array.from(q).length > 512))) || (tool === "execute" && !code.trim()) || (tool === "install" && !install.source.trim())
    || (tool === "uninstall" && (!active || !confirmed)) || (tool === "read" && !active);

  useEffect(() => {
    function runShortcut(event: KeyboardEvent) {
      if (!(event.ctrlKey || event.metaKey) || event.key !== "Enter" || document.querySelector("dialog[open]")) return;
      event.preventDefault();
      if (!disabled && !event.repeat) form.current?.requestSubmit();
    }
    window.addEventListener("keydown", runShortcut);
    return () => window.removeEventListener("keydown", runShortcut);
  }, [disabled]);

  async function run() {
    if (disabled) return;
    setBusy(true);
    const start = performance.now();
    const next: Output = { result: null, logs: [], duration: 0 };
    try {
      switch (tool) {
        case "execute": {
          const response = await executeCode({ code, skill: active?.slug, timeoutMs: Number(timeout) });
          next.result = response.result;
          next.error = response.ok ? null : response.error ?? t("Échec de l’exécution", "Execution failed");
          next.logs = response.logs;
          next.duration = response.durationMs;
          break;
        }
        case "resolve":
          next.result = await resolveSkills(intents, auto, project || undefined);
          break;
        case "search":
          next.result = await searchSkills(query, limit ? Number(limit) : undefined, tag.trim() || undefined);
          break;
        case "read":
          next.result = await readSkillFile(slug, path || undefined);
          break;
        case "install": {
          const installed = await installSkill({ ...install, source: install.source.trim(), name: install.name?.trim() || null });
          next.result = installed;
          setSlug(installed.slug);
          selectSkill(installed.slug);
          setPath("");
          await refresh();
          break;
        }
        case "uninstall": {
          const removed = await uninstallSkill(slug);
          next.result = removed;
          if (removed.removed) {
            setSlug(skills.find((s) => s.slug !== slug)?.slug ?? "");
            setPath("");
            if (selectedSlug === slug) selectSkill(null);
            await refresh();
          }
          setConfirmed(false);
          break;
        }
      }
    } catch (e) {
      next.error = errorMessage(e);
    } finally {
      if (tool !== "execute" || next.error) next.duration = Math.round(performance.now() - start);
      setOutputs((previous) => ({ ...previous, [tool]: next }));
      setBusy(false);
    }
  }

  return (
    <form ref={form} className="playground" onSubmit={(event) => { event.preventDefault(); void run(); }}>
      <header className="play-tools row">
        <Choices<Tool> variant="tabs" label={t("Outils MCP", "MCP tools")} value={tool}
          options={tools.map((name) => [name, name])} disabled={busy}
          onChange={(next) => { setTool(next); setConfirmed(false); }} />
        <div className="actions">
          <kbd>{t("Ctrl + Entrée", "Ctrl + Enter")}</kbd>
          <button type="submit" className="btn primary" disabled={disabled}>
            <Play size={16} />{busy ? t("En cours…", "Running…") : t("Exécuter", "Run")}
          </button>
        </div>
      </header>
      <section className="play-input">
        <div className="play-title row">
          <h3>{tool === "execute" ? "JavaScript" : tool}</h3>
          <code>{tool === "execute" ? isTauriRuntime() ? "Boa" : t("Aperçu navigateur", "Browser preview") : "MCP"}</code>
        </div>
        {tool === "execute" ? <>
          <CodeEditor code={code} onChange={setCode} />
          <div className="api-hints">
            <strong>API Boa</strong>
            <div>{signatures.map((signature) => <code key={signature} title={signature}>{signature.split("(")[0]}</code>)}</div>
          </div>
        </> : <div className="play-form">
          {tool === "resolve" && <>
            <label className="field">{t("Une demande par ligne (8 maximum)", "One request per line (up to 8)")}
              <textarea name="queries" rows={4} value={requests} onChange={e => setRequests(e.target.value)} />
            </label>
            {!!Object.keys(settings.projects ?? {}).length && <label className="field">{t("Profil", "Profile")}
              <select value={project} onChange={e => setProject(e.target.value)}>
                <option value="">{t("Par défaut", "Default")}</option>
                {Object.keys(settings.projects ?? {}).sort().map(p => <option key={p}>{p}</option>)}
              </select>
            </label>}
            {isTauriRuntime() && <Checkbox checked={auto} onChange={setAuto} label={t("Résolution automatique", "Automatic resolution")} />}
          </>}
          {tool === "search" && <>
            <label className="field">{t("Recherche", "Query")}
              <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder={t("Tous les skills", "All skills")} />
            </label>
            <label className="field">{t("Résultats maximum", "Maximum results")}
              <input type="number" min={1} max={500} placeholder={t("Par défaut", "Default")} value={limit}
                onChange={(e) => setLimit(e.target.value)} />
            </label>
            <label className="field">Tag<input value={tag} onChange={(e) => setTag(e.target.value)} /></label>
          </>}
          {(tool === "read" || tool === "uninstall") && <>
            <label className="field">Skill
              <select value={slug} required disabled={!skills.length} onChange={(e) => {
                setSlug(e.target.value); setPath(""); setConfirmed(false);
              }}>
                {!skills.length && <option value="">{t("Aucun skill installé", "No skills installed")}</option>}
                {skills.map((s) => <option key={s.slug} value={s.slug}>{s.slug}</option>)}
              </select>
            </label>
            {active && tool === "read" && <label className="field">{t("Fichier", "File")}
              <select value={path || skillFiles(active)[0]} onChange={(e) => setPath(e.target.value)}>
                {skillFiles(active).map((entry) => <option key={entry}>{entry}</option>)}
              </select>
            </label>}
            {active && tool === "uninstall" && <label className="destructive confirm-remove">
              <Checkbox checked={confirmed} onChange={setConfirmed} label={t("Confirmer la suppression", "Confirm deletion")} />
              {t("Supprimer « {slug} » et tous ses fichiers de Skeel", "Delete “{slug}” and its files from Skeel",{slug})}
            </label>}
          </>}
          {tool === "install" && <InstallFields value={install} onChange={setInstall} disabled={busy} />}
        </div>}
      </section>
      <section className="play-output">
        <div className="play-title row">
          <h3>{t("Résultat", "Result")}</h3>
          <code>{output?.error ? t("Erreur", "Error") : "JSON"}</code>
          {output && <code>{!output.error && <span className="dot active" />}{formatDuration(output.duration)}</code>}
          <CopyButton value={result} iconOnly disabled={!output} label={t("Copier le résultat", "Copy result")} />
        </div>
        <div className="result" aria-live="polite">
          {output ? <pre role={output.error ? "alert" : undefined}>{result}</pre> :
            <p>{t("Exécutez l’outil pour afficher le résultat.", "Run the tool to see the result.")}</p>}
        </div>
        <div className="logs">
          <header className="row">
            <h3>{t("Journal", "Logs")}</h3>
            <button type="button" className="text-button" disabled={!output?.logs.length}
              onClick={() => setOutputs({ ...outputs, [tool]: { ...output!, logs: [] } })}>{t("Effacer", "Clear")}</button>
          </header>
          {output?.logs.map((line, i) => <div key={i}><code>console.log</code><pre>{line}</pre></div>)}
        </div>
        <footer className="row">
          <code>{tool}</code>
          {output && !output.error && <span>{count(Array.isArray(output.result) ? output.result.length : 1, "résultat", "result")}</span>}
          {tool === "execute" && <label>{t("Délai maximal", "Timeout")}
            <input type="number" min={100} max={30000} required value={timeout}
              onChange={(e) => setTimeoutMs(e.target.value)} /> ms
          </label>}
        </footer>
      </section>
    </form>
  );
}
