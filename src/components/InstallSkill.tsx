import { useState } from "react";
import { File, FolderOpen, Plus } from "lucide-react";
import { installSkill, pickDirectory, pickSkillFile } from "../api/tauri";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { displayPath, useWorkspace } from "../lib/workspace";
import type { InstallRequest } from "../types";
import { Modal, Switch } from "./ui";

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
  const title = t("Installer un skill", "Install a skill");

  async function install() {
    setBusy(true);
    setError("");
    try {
      const result = await installSkill({ ...request, source: request.source.trim(), name: request.name?.trim() || null });
      await refresh();
      onInstalled(result.slug);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title={title} onClose={onClose} busy={busy} className="install-modal">
      <form onSubmit={(event) => { event.preventDefault(); void install(); }}>
        <h2>{title}</h2>
        <p>{t("Choisissez un dossier, un fichier Markdown (.md) ou une archive ZIP. Vous pouvez aussi coller une URL.",
          "Choose a folder, a Markdown file (.md), a ZIP archive or paste a URL.")}</p>
        <InstallFields value={request} onChange={setRequest} disabled={busy} />
        <p>{t("Destination","Destination")} · <code title={status.storePath}>{displayPath(status.storePath)}</code></p>
        {error && <p role="alert">{error}</p>}
        <footer className="row">
          <button type="button" className="text-button" disabled={busy} onClick={onClose}>{t("Annuler", "Cancel")}</button>
          <button type="submit" className="btn primary" disabled={!request.source.trim() || busy}>
            <Plus size={16} />{t("Installer le skill", "Install skill")}
          </button>
        </footer>
      </form>
    </Modal>
  );
}
