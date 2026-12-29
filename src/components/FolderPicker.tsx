import { useState } from "react";
import { Plus } from "lucide-react";
import { installSkill } from "../api/tauri";
import { useI18n } from "../lib/i18n";
import { errorMessage } from "../lib/format";
import { useWorkspace } from "../lib/workspace";
import { Modal, SearchBox } from "./ui";

export type FolderChoice = { source: string; label: string };
export function FolderPicker({ choices, initial, origin, name, overwrite, close, done }: {
  choices: FolderChoice[];
  initial?: string;
  origin: string;
  name?: string | null;
  overwrite?: boolean;
  close: () => void;
  done: (slug: string) => void;
}) {
  const { t, number } = useI18n();
  const { refresh, notify } = useWorkspace();
  const [picked, setPicked] = useState(new Set(initial ? [initial] : []));
  const [query, search] = useState("");
  const [progress, setProgress] = useState<number>();
  const [failures, setFailures] = useState<string[]>([]);
  const [installed, setInstalled] = useState(new Set<string>());
  const busy = progress !== undefined;
  const title = t("Ajouter à Skeel", "Add to Skeel");
  const rows = choices.filter((s) => s.label.toLowerCase().includes(query.trim().toLowerCase()));
  const available = rows.filter((s) => !installed.has(s.source));
  const all = available.length > 0 && available.every((s) => picked.has(s.source));
  const change = (items: FolderChoice[], value: boolean) => {
    const next = new Set(picked);
    for (const { source } of items) {
      if (value) next.add(source);
      else next.delete(source);
    }
    setPicked(next);
  };
  async function submit() {
    if (busy || !picked.size) return;
    const batch = choices.filter(({ source }) => picked.has(source) && !installed.has(source));
    const errors: string[] = [];
    const successes: string[] = [];
    const pending = new Set(picked);
    const completed = new Set(installed);
    setFailures([]);
    setProgress(0);
    try {
      // A bulk import cannot silently overwrite a duplicate, even within the same batch.
      for (const [i, choice] of batch.entries()) {
        try {
          const single = batch.length === 1 && !installed.size;
          const result = await installSkill({ source: choice.source, name: single ? name?.trim() || null : null,
            overwrite: single && !!overwrite });
          successes.push(result.slug);
          completed.add(choice.source);
          pending.delete(choice.source);
        } catch (e) {
          errors.push(choice.label + " · " + errorMessage(e));
        }
        setProgress(i + 1);
      }
      setInstalled(completed);
      setPicked(pending);
      if (successes.length) {
        await refresh();
        notify(t("Skills installés", "Skills installed") + " · " + number(successes.length));
        if (!errors.length) done(successes[0]);
      }
    } catch (e) {
      errors.push(errorMessage(e));
    } finally {
      setFailures(errors);
      setProgress(undefined);
    }
  }
  return <Modal title={title} onClose={close} busy={busy} className="install-modal github-intake">
    <form onSubmit={(event) => { event.preventDefault(); void submit(); }}>
      <h2>{title}</h2>
      <code className="ellipsis" title={origin}>{origin}</code>
      {choices.length > 6 && <SearchBox value={query} onChange={search} placeholder={t("Rechercher un skill", "Search skills")} />}
      <div className="row pick-all">
        <button type="button" className="text-button" disabled={busy || !available.length}
          onClick={() => change(available, !all)}>
          {all ? t("Tout désélectionner", "Deselect all") : t("Tout sélectionner", "Select all")}
          {query && " (" + number(available.length) + ")"}
        </button>
        <span>{busy ? number(progress) + " / " + number(picked.size) : number(picked.size) + " / " + number(choices.length)}</span>
      </div>
      <fieldset className="github-choices" disabled={busy}>
        {rows.map((choice) => <label key={choice.source}>
          <input type="checkbox" name="choice" value={choice.source} checked={picked.has(choice.source)}
            disabled={installed.has(choice.source)} onChange={(e) => change([choice], e.target.checked)} />
          <code>{choice.label}</code>
          {installed.has(choice.source) && <small>✓</small>}
        </label>)}
        {!rows.length && <p>{t("Aucun résultat", "No results")}</p>}
      </fieldset>
      {picked.size === 1 && overwrite && !installed.size
        ? <p>{t("Écraser si le skill existe", "Overwrite existing skill")}</p>
        : <small>{t("Les skills existants seront conservés. Les agents MCP pourront lire les fichiers installés.", "Existing skills will be kept. MCP agents can read installed files.")}</small>}
      {failures.length > 0 && <div role="alert" className="batch-issues">{failures.map((e) => <p key={e}>{e}</p>)}</div>}
      <footer className="row">
        <button type="button" className="text-button" disabled={busy} onClick={close}>
          {installed.size ? t("Fermer", "Close") : t("Annuler", "Cancel")}
        </button>
        <button type="submit" className="btn primary" disabled={busy || !picked.size}>
          <Plus size={16} />{busy ? t("En cours…", "Working…") : title}
          {!busy && picked.size > 1 && " (" + number(picked.size) + ")"}
        </button>
      </footer>
    </form>
  </Modal>;
}
