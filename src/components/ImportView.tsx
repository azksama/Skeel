import { useState } from "react";
import { Plus, RefreshCw, X } from "lucide-react";
import { importSkills, pickDirectory } from "../api/tauri";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { displayPath, useWorkspace } from "../lib/workspace";
import type { ImportReport } from "../types";
import { DeleteSources, Report, SourceGroups, useSources } from "./Sources";
import { Switch } from "./ui";

export default function ImportView() {
  const { t, count } = useI18n();
  const { settings, save, refresh, notify, selectSkill } = useWorkspace();
  const [busy, setBusy] = useState(false);
  const [overwrite, setOverwrite] = useState(false);
  const [report, setReport] = useState<ImportReport>();
  const sources = useSources(overwrite);
  const n = sources.selected.size;
  const { customScanDirs: dirs, deleteSourcesOnImport: remove } = settings;

  async function run(task: () => Promise<void>) {
    setBusy(true);
    try {
      await task();
    } catch (e) {
      notify(errorMessage(e), true);
    } finally {
      setBusy(false);
    }
  }

  async function updateDirs(next: string[]) {
    await save({ customScanDirs: [...new Set(next)] });
    await refresh();
  }

  async function submit() {
    const result = await importSkills({ skillPaths: [...sources.selected], overwrite, deleteSources: remove });
    setReport(result);
    const imported = result.items.filter((item) => item.status === "imported");
    sources.choose(imported.map((s) => s.sourcePath), false);
    if (imported[0]?.slug) selectSkill(imported[0].slug);
    await refresh();
  }

  return (
    <div className="split">
      <aside className="rail import-rail">
        <div className="import-options">
          <h2>{t("Importer depuis vos outils", "Import from your tools")}</h2>
          <p>{t("Skeel cherche les fichiers SKILL.md de vos éditeurs et des dossiers de projet que vous ajoutez.",
            "Skeel looks for SKILL.md files in your editors and any project folders you add.")}</p>
          <div className="actions">
            <button type="button" className="btn" disabled={busy} onClick={() => void run(refresh)}>
              <RefreshCw size={16} />{t("Rescanner", "Rescan")}
            </button>
            <button type="button" className="btn" disabled={busy} onClick={() => void run(async () => {
              const dir = await pickDirectory();
              if (dir) await updateDirs([...dirs, dir]);
            })}>
              <Plus size={16} />{t("Dossier projet", "Project folder")}
            </button>
          </div>
          {dirs.map((dir) => (
            <div className="custom-dir row" key={dir}>
              <code className="ellipsis" title={dir}>{displayPath(dir)}</code>
              <button className="icon-btn" type="button" aria-label={t("Retirer de l’analyse", "Remove from scan") + " " + dir}
                disabled={busy} onClick={() => void run(() => updateDirs(dirs.filter((d) => d !== dir)))}><X size={15} /></button>
            </div>
          ))}
          <hr />
          <DeleteSources disabled={busy} onSaving={setBusy} />
          <Switch label={t("Écraser les doublons", "Overwrite duplicates")} checked={overwrite} onChange={setOverwrite}
            disabled={busy} description={overwrite
              ? t("Les versions sélectionnées remplaceront celles de Skeel.", "Selected skills will replace the versions in Skeel.")
              : t("La version déjà dans Skeel sera conservée.", "The existing version in Skeel will be kept.")} />
        </div>
        <footer className="import-bar">
          <div aria-live="polite">
            <strong>{count(n, "skill")} {t(n > 1 ? "sélectionnés" : "sélectionné", "selected")}</strong>
            <span>{count(sources.scope, "source")}</span>
          </div>
          {sources.conflicting && <p role="alert">{t("Sélectionnez une seule source par identifiant de skill.",
            "Select only one source per skill ID.")}</p>}
          <button type="button" className="btn primary" disabled={!n || busy || sources.conflicting}
            onClick={() => void run(submit)}>
            {remove ? t("Importer et supprimer", "Import and delete") : t("Importer et conserver les originaux", "Import and keep originals")} ({n})
          </button>
        </footer>
      </aside>
      <section className="reading import-list">
        <header className="row">
          <h2>{t("Sources","Sources")}</h2>
          <p>{count(sources.groups.length, "dossier", "folder")} · {count(sources.all.length, "skill")}</p>
        </header>
        {report && <Report report={report} />}
        <SourceGroups sources={sources} disabled={busy} />
      </section>
    </div>
  );
}
