import { useState } from "react";
import { File, FolderOpen, Plus } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { githubUrl } from "../lib/maintenance";
import { installSkill, isTauriRuntime, pickDirectory, pickSkillFile } from "../api/tauri";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { displayPath, useWorkspace } from "../lib/workspace";
import type { InstallRequest, RepoSource } from "../types";
import { Modal, Switch } from "./ui";
import { FolderPicker, type FolderChoice } from "./FolderPicker";

export function InstallFields({ value, onChange, disabled }: {
  value: InstallRequest;
  onChange: (value: InstallRequest) => void;
  disabled: boolean;
}) {
  const { t } = useI18n();
  const [error, setError] = useState("");
  async function pick(directory: boolean) {
    setError("");
    try {
      const source = await (directory ? pickDirectory() : pickSkillFile());
      if (source) onChange({ ...value, source });
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  return (
    <fieldset className="install-fields" disabled={disabled}>
      <label className="field">{t("Chemin ou URL", "Path or URL")}
        <input required value={value.source} placeholder={t("Fichier, dossier ou URL GitHub", "File, folder or GitHub URL")}
          spellCheck={false} onChange={(e) => onChange({ ...value, source: e.target.value })} />
      </label>
      <div className="actions">
        <button type="button" className="btn" onClick={() => void pick(false)}>
          <File size={16} />{t("Parcourir", "Browse")}
        </button>
        <button type="button" className="btn" onClick={() => void pick(true)}>
          <FolderOpen size={16} />{t("Dossier", "Folder")}
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      <label className="field">{t("Nom du skill", "Skill name")}
        <input placeholder={t("Facultatif", "Optional")} value={value.name ?? ""}
          onChange={(e) => onChange({ ...value, name: e.target.value || null })} />
      </label>
      <Switch label={t("Écraser si le skill existe", "Overwrite existing skill")}
        checked={!!value.overwrite} onChange={(overwrite) => onChange({ ...value, overwrite })} />
    </fieldset>
  );
}

export default function InstallSkill({ onClose, onInstalled }: {
  onClose: () => void;
  onInstalled: (slug: string) => void;
}) {
  const { t } = useI18n();
  const { status, refresh } = useWorkspace();
  const [request, setRequest] = useState<InstallRequest>({ source: "" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [choices, setChoices] = useState<FolderChoice[]>([]);
  const [wholeFolder, includeFolder] = useState(false);
  const source = request.source.trim();
  const github = /^https:\/\/github\.com\/[\w.-]+\/[\w.-]+(?:\/(?:tree\/.+|blob\/.+\/SKILL\.md)?|[?#].*)?$/i.test(source);
  const localFile = !source.includes("://") && /[\\/]SKILL\.md$/i.test(source);
  const title = t("Installer un skill", "Install a skill");

  async function install() {
    setBusy(true);
    setError("");
    try {
      let target = localFile && wholeFolder ? source.replace(/[\\/]SKILL\.md$/i, "") : source;
      if (github && isTauriRuntime()) {
        const list = await invoke<RepoSource[]>("github_skills", { url: source });
        if (list.length > 1) {
          setChoices(list.map((s) => ({ source: githubUrl(s), label: s.path || s.repo })));
          return;
        }
      } else if (isTauriRuntime() && !target.includes("://")) {
        const folders = await invoke<string[]>("local_skill_folders", { source: target });
        if (folders.length > 1) {
          setChoices(folders.map((path) => ({ source: path, label: path.slice(target.length).replace(/^[\\/]+/, "") || path })));
          return;
        }
        if (folders.length) target = folders[0];
      }
      const result = await installSkill({ ...request, source: target, name: request.name?.trim() || null });
      await refresh();
      onInstalled(result.slug);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  if (choices.length) return <FolderPicker choices={choices} origin={source} name={request.name}
    overwrite={request.overwrite} close={() => setChoices([])} done={onInstalled} />;
  return (
    <Modal title={title} onClose={onClose} busy={busy} className="install-modal">
      <form onSubmit={(event) => { event.preventDefault(); void install(); }}>
        <h2>{title}</h2>
        <p>{t("Choisissez un dossier, un fichier Markdown (.md) ou une archive ZIP. Vous pouvez aussi coller une URL.",
          "Choose a folder, a Markdown file (.md), a ZIP archive or paste a URL.")}</p>
        <InstallFields value={request} onChange={(next) => {
          if (next.source !== request.source) {
            includeFolder(false);
            setChoices([]);
            setError("");
          }
          setRequest(next);
        }} disabled={busy} />
        {localFile && <Switch label={t("Inclure tout le dossier du skill", "Include the entire skill folder")}
          checked={wholeFolder} onChange={includeFolder} />}
        {github && <small>{t("Les agents connectés au MCP pourront lire ce skill, même si le dépôt est privé.", "Connected MCP agents can read this skill even if the repository is private.")}</small>}
        <p>{t("Destination","Destination")} · <code title={status.storePath}>{displayPath(status.storePath)}</code></p>
        {error && <p role="alert">{error}</p>}
        <footer className="row">
          <button type="button" className="text-button" disabled={busy} onClick={onClose}>{t("Annuler", "Cancel")}</button>
          <button type="submit" className="btn primary" disabled={!source || busy}>
            <Plus size={16} />{busy ? t("En cours…", "Working…") : t("Installer le skill", "Install skill")}
          </button>
        </footer>
      </form>
    </Modal>
  );
}
