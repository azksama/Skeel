import { useState } from "react";
import { useWorkspace } from "../lib/workspace";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { Switch } from "./ui";

const values = (value: string) => Array.from(new Set(value.split(/[,，]/).map(s => s.trim()).filter(Boolean)));

export default function ProjectProfiles() {
  const { t } = useI18n();
  const { settings, save, notify } = useWorkspace();
  const projects = settings.projects ?? {};
  const [selected, select] = useState("");
  const profile = selected ? projects[selected] : undefined;
  const [history, setHistory] = useState(false);
  const [codexGuide, setCodexGuide] = useState(false);
  const [autoResolve, setAutoResolve] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  function choose(id: string) {
    select(id);
    setError("");
    setHistory(Boolean(id && projects[id]?.history));
    setCodexGuide(Boolean(id && projects[id]?.codexGuide));
    setAutoResolve(Boolean(id && projects[id]?.autoResolve));
  }

  async function persist(form: HTMLFormElement, remove = false) {
    const data = new FormData(form);
    const id = selected || String(data.get("project")).trim();
    if (!id || new TextEncoder().encode(id).length > 128 || (!selected && Object.prototype.hasOwnProperty.call(projects, id))) {
      setError(t("Choisis un identifiant unique de 1 à 128 octets.", "Choose a unique ID of 1 to 128 bytes."));
      return;
    }
    const next = new Map(Object.entries(projects));
    if (remove) {
      next.delete(id);
    } else {
      next.set(id, {
        technologies: values(String(data.get("technologies"))),
        categories: values(String(data.get("categories"))),
        preferred: values(String(data.get("preferred"))),
        collections: data.getAll("collection").map(String),
        history, codexGuide, autoResolve,
      });
    }
    setBusy(true);
    setError("");
    try {
      await save({ projects: Object.fromEntries(next) });
      if (remove) choose("");
      else select(id);
      notify(t("Réglages enregistrés.", "Settings saved."));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  const groups = Array.from(new Set([...(settings.collections ?? []).map(c => c.name), ...(profile?.collections ?? [])]));
  return (
    <details className="project-profiles">
      <summary>{t("Profils de recherche", "Search profiles")}</summary>
      <p>{t("Dans ton éditeur, donne à SKEEL_PROJECT la valeur de l’identifiant. Sépare les valeurs par des virgules.", "Set SKEEL_PROJECT in your editor to the project ID. Separate values with commas.")}</p>
      <form key={selected} onSubmit={event => { event.preventDefault(); void persist(event.currentTarget); }}>
        <label className="field">{t("Profil", "Profile")}
          <select value={selected} onChange={event => choose(event.target.value)} disabled={busy}>
            <option value="">{t("Nouveau profil", "New profile")}</option>
            {Object.keys(projects).sort().map(id => <option key={id}>{id}</option>)}
          </select>
        </label>
        {!selected && <label className="field">{t("Identifiant du projet", "Project ID")}
          <input required name="project" placeholder="my-game" maxLength={128} />
        </label>}
        <label className="field">{t("Technologies", "Technologies")}
          <input name="technologies" defaultValue={profile?.technologies.join(", ")} placeholder="Unity, C#" />
        </label>
        <label className="field">{t("Catégories prioritaires", "Priority categories")}
          <input name="categories" defaultValue={profile?.categories.join(", ")} placeholder="gameplay, vfx, audio" />
        </label>
        <label className="field">{t("Skills prioritaires", "Preferred skills")}
          <input name="preferred" defaultValue={profile?.preferred.join(", ")} placeholder="unity-cli, game-design" />
        </label>
        {!!groups.length && <fieldset><legend>{t("Collections prioritaires", "Priority collections")}</legend>
          {groups.map(name => <label key={name}><input type="checkbox" name="collection" value={name}
            defaultChecked={profile?.collections.includes(name)} /> {name}</label>)}
        </fieldset>}
        <Switch label={t("Mémoriser les sélections", "Remember selections")} checked={history}
          description={t("Historique local à ce projet. Le désactiver efface les sélections enregistrées.", "History stays local to this project. Turning it off clears saved selections.")}
          onChange={setHistory} />
        <Switch label={t("Résolution automatique", "Automatic resolution")} checked={autoResolve}
          description={t("Avec Stdio, resolve peut charger un résultat très fiable sans exécuter de script.", "Over Stdio, resolve can load a high-confidence match without running scripts.")}
          onChange={setAutoResolve} />
        <Switch label={t("Guide de projet Codex", "Codex project guide")} checked={codexGuide}
          description={t("Envoie à Codex jusqu’à quatre identifiants de skills prioritaires au démarrage de Stdio. Reconnecte le client après modification.", "Send Codex up to four preferred skill IDs at Stdio startup. Reconnect after changes.")}
          onChange={setCodexGuide} />
        {error && <p role="alert">{error}</p>}
        <div className="row">
          {selected && <button className="btn" type="button" disabled={busy}
            onClick={e => void persist(e.currentTarget.form!, true)}>{t("Supprimer le profil", "Delete profile")}</button>}
          <button className="btn primary" type="submit" disabled={busy}>{t("Enregistrer", "Save")}</button>
        </div>
      </form>
    </details>
  );
}
