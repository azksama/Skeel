import { useState } from "react";
import EditorIcon from "./EditorIcon";
import { invoke } from "@tauri-apps/api/core";
import { ArrowLeft, ArrowRight, Check, Download, Link2, RefreshCw, Undo2 } from "lucide-react";
import { useI18n } from "../lib/i18n";
import { useWorkspace, displayPath } from "../lib/workspace";
import { copiesIn, githubUrl } from "../lib/maintenance";
import { errorMessage } from "../lib/format";
import type { SkillVersion } from "../types";
import { CopyButton, Modal, SearchBox, Switch } from "./ui";

export function LibraryLinks() {
  const { t } = useI18n();
  const { harnesses, navigate, maintenance } = useWorkspace();
  const pending = maintenance.versions.filter((v) => v.state === "update").length;
  const copies = copiesIn(harnesses).filter((s) => s.copyState !== "nameOnly").length;
  return (
    <div className="library-links">
      <button className="text-button" onClick={() => navigate("updates")}>
        {t("Mises à jour", "Updates")}
        {pending > 0 && <small>{pending}</small>}
      </button>
      <button className="text-button" onClick={() => navigate("copies")}>
        {t("Copies locales", "Local copies")}
        {copies > 0 && <small>{copies}</small>}
      </button>
    </div>
  );
}

export function CopiesView() {
  const { t } = useI18n();
  const { harnesses, selectSkill, navigate, refresh } = useWorkspace();
  const [query, search] = useState("");
  const [filter, set] = useState("");
  const rows = copiesIn(harnesses);
  const selected = rows.filter(
    (s) =>
      (!filter || filter === s.copyState) &&
      [s.name, s.slug, s.editor, s.sourcePath].join(" ").toLowerCase().includes(query.toLowerCase()),
  );
  const types = [
    ["", t("Tous les dossiers", "All folders")],
    ["identical", t("Identiques", "Identical")],
    ["changed", t("Contenu différent", "Different content")],
    ["nameOnly", t("Même nom", "Same name")],
  ];
  return (
    <div className="split organize">
      <aside className="rail organizer-rail">
        <button className="text-button go-back" onClick={() => navigate("skills")}>
          <ArrowLeft size={16} />
          {t("Mes skills", "My skills")}
        </button>
        <h1>{t("Copies locales", "Local copies")}</h1>
        <SearchBox value={query} onChange={search} placeholder={t("Skill ou éditeur", "Skill or editor")} />
        <div className="filter-choices">
          {types.map(([key, title]) => (
            <button type="button" key={key} aria-pressed={key === filter} onClick={() => set(key)}>
              {title}
              <small>{rows.filter((s) => !key || s.copyState === key).length}</small>
            </button>
          ))}
        </div>
        <footer>
          <button className="btn" onClick={() => void refresh()}>
            <RefreshCw size={16} />
            {t("Rechercher à nouveau", "Rescan folders")}
          </button>
        </footer>
      </aside>
      <section className="reading collection">
        <h2>{t("Fichiers encore dans vos éditeurs", "Files still in your editors")}</h2>
        <p>
          {t(
            "Les instructions, références et scripts sont comparés à la copie de Skeel. Deux skills de même nom peuvent être différents.",
            "Instructions, references and scripts are compared to your Skeel copy. A matching name alone does not mean identical files.",
          )}
        </p>
        <div className="copy-list">
          {selected.map((s) => (
            <article key={s.sourcePath}>
              <div className="row">
                <button
                  className="text-button"
                  onClick={() => {
                    selectSkill(s.storedSlug);
                    navigate("skills");
                  }}
                >
                  <strong>{s.storedSlug}</strong>
                  <ArrowRight size={15} />
                </button>
                <span className="copy-label">
                  {s.copyState === "identical" && <Check size={14} />}
                  {types.find(([k]) => k === s.copyState)?.[1] || t("À comparer", "Review")}
                </span>
              </div>
              <p className="editor-label">
                <EditorIcon id={s.harnessId} size={16} />
                {s.editor}
              </p>
              <div className="row">
                <code>{displayPath(s.sourcePath)}</code>
                <CopyButton value={s.sourcePath} iconOnly label={t("Copier le chemin", "Copy path")} />
              </div>
            </article>
          ))}
          {!selected.length && (
            <p className="empty-note">
              {t("Aucune copie trouvée pour cette sélection.", "No copies found for this selection.")}
            </p>
          )}
        </div>
      </section>
    </div>
  );
}

function VersionRow({ row }: { row: SkillVersion }) {
  const { t } = useI18n();
  const { selectSkill, navigate, refresh, notify, maintenance, settings } = useWorkspace();
  const [dialog, setDialog] = useState<"link" | "restore" | "auto">();
  const [url, setUrl] = useState(row.source ? githubUrl(row.source) : "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const { patchVersion, checkSkills, checkingSkills } = maintenance;
  const labels = {
    update: t("Nouvelle version", "Update available"),
    updated: t("Mis à jour", "Updated"),
    current: t("À jour", "Up to date"),
    unchecked: t("Version à vérifier", "Not checked yet"),
    candidate: t("Dépôt à confirmer", "Confirm source"),
    unlinked: t("Source inconnue", "Unknown source"),
    modified: t("Fichiers locaux modifiés · mise à jour suspendue", "Local edits · updates paused"),
    removed: t("Dossier retiré du dépôt · copie locale conservée", "Removed upstream · local copy kept"),
    error: t("Vérification impossible", "Check failed"),
  };
  const supported =
    !!row.revision &&
    ["tracked", "verified"].includes(row.kind) &&
    !["error", "removed", "modified"].includes(row.state);
  async function run(action: "link" | "restore" | "update" | "auto" | "manual") {
    setBusy(true);
    setError("");
    try {
      const args = { slug: row.slug, digest: row.digest };
      if (action === "link") {
        const linked = await invoke<SkillVersion>("connect_source", { ...args, url });
        patchVersion(linked);
        notify(
          t("Dépôt associé. Les fichiers locaux sont conservés.", "Source linked. Local files preserved."),
        );
      } else if (action === "update") {
        const updated = await invoke<SkillVersion>("update_skill", { ...args, revision: row.latest });
        patchVersion(updated);
        await refresh();
        notify(
          row.slug + t(" mis à jour. Copie précédente sauvegardée.", " updated. Previous copy backed up."),
        );
      } else if (action === "restore") {
        await invoke("restore_skill", args);
        await refresh();
        await checkSkills(false);
        notify(t("Version précédente restaurée.", "Previous version restored."));
      } else {
        const automatic = action === "auto";
        await invoke("set_skill_auto", { ...args, enabled: automatic });
        patchVersion({ ...row, kind: "tracked", automatic });
      }
      setDialog(undefined);
    } catch (e) {
      const message = errorMessage(e);
      if (dialog) setError(message);
      else notify(message, true);
    } finally {
      setBusy(false);
    }
  }
  const short = (s: string) => s.slice(0, 8);
  const confirm =
    dialog === "link"
      ? t("Associer un dépôt", "Link repository")
      : dialog === "restore"
        ? t("Restaurer la copie précédente", "Restore previous copy")
        : t("Autoriser les mises à jour automatiques", "Allow automatic updates");
  return (
    <article className="version-row">
      <div className="version-main">
        <div>
          <button
            className="text-button"
            onClick={() => {
              selectSkill(row.slug);
              navigate("skills");
            }}
          >
            <strong>{row.slug}</strong>
            <ArrowRight size={14} />
          </button>
          {row.source && (
            <code title={githubUrl(row.source)}>
              {row.source.repo} · {row.source.path || "/"}
            </code>
          )}
          <p className="version-detail">
            {row.digest && (
              <code title={row.revision || row.digest}>
                {row.revision ? short(row.revision) : "local " + short(row.digest)}
                {row.state === "update" && row.latest && " → " + short(row.latest)}
              </code>
            )}
            <span>{labels[row.state]}</span>
          </p>
          {row.message && <p>{errorMessage(row.message)}</p>}
        </div>
        {row.state === "update" ? (
          <button
            className="btn primary"
            disabled={busy || checkingSkills}
            onClick={() => void run("update")}
          >
            <Download size={15} />
            {busy ? t("Installation…", "Installing…") : t("Mettre à jour", "Update")}
          </button>
        ) : (
          <button
            className="btn"
            disabled={!row.digest || busy || checkingSkills}
            onClick={() => {
              setError("");
              setDialog("link");
            }}
          >
            <Link2 size={15} />
            {row.state === "candidate"
              ? t("Vérifier", "Review")
              : row.source
                ? t("Source", "Source")
                : t("Associer", "Link")}
          </button>
        )}
      </div>
      {(row.backup || supported || row.automatic) && (
        <div className="version-options">
          {row.backup && (
            <button
              className="text-button"
              disabled={busy || checkingSkills}
              onClick={() => {
                setError("");
                setDialog("restore");
              }}
            >
              <Undo2 size={14} />
              {t("Restaurer", "Restore")}
            </button>
          )}
          {(supported || row.automatic) && (
            <Switch
              label={t("Mise à jour automatique", "Automatic updates")}
              checked={row.automatic}
              disabled={busy || checkingSkills || (!row.automatic && !settings.checkSkillUpdates)}
              onChange={(next) => {
                if (next) {
                  setError("");
                  setDialog("auto");
                } else void run("manual");
              }}
            />
          )}
        </div>
      )}
      {dialog && (
        <Modal title={confirm} onClose={() => setDialog(undefined)} busy={busy} className="install-modal">
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void run(dialog);
            }}
          >
            <h2>{confirm}</h2>
            <strong>{row.slug}</strong>
            {dialog === "link" ? (
              <>
                <label className="field">
                  {t("Dépôt ou dossier GitHub public", "Public GitHub repository or folder")}
                  <input
                    required
                    type="url"
                    value={url}
                    onChange={(e) => setUrl(e.target.value)}
                    placeholder="https://github.com/…"
                  />
                </label>
                <p>
                  {t(
                    "Vérifiez l’auteur et le dossier. L’association seule conserve vos fichiers et désactive la mise à jour automatique.",
                    "Verify the author and folder. Linking preserves your files and disables automatic updates.",
                  )}
                </p>
              </>
            ) : dialog === "restore" ? (
              <p>
                {t(
                  "La version actuelle sera sauvegardée et les mises à jour automatiques de ce skill seront suspendues.",
                  "The current version will be backed up and automatic updates for this skill will be paused.",
                )}
              </p>
            ) : (
              <p>
                {t(
                  "Les nouvelles instructions et les scripts de ce dépôt seront téléchargés sans autre confirmation. Activez cette option uniquement pour une source de confiance.",
                  "New instructions and scripts from this repository will be downloaded without further confirmation. Enable only for a trusted source.",
                )}{" "}
                <code>{row.source?.repo}</code>
              </p>
            )}
            {error && <p role="alert">{error}</p>}
            <footer className="row">
              <button
                type="button"
                disabled={busy}
                className="text-button"
                onClick={() => setDialog(undefined)}
              >
                {t("Annuler", "Cancel")}
              </button>
              <button type="submit" className="btn primary" disabled={busy}>
                {busy ? t("En cours…", "Working…") : t("Confirmer", "Confirm")}
              </button>
            </footer>
          </form>
        </Modal>
      )}
    </article>
  );
}

export function VersionsView() {
  const { t, language } = useI18n();
  const { maintenance, settings, save, notify, navigate, selectedSlug } = useWorkspace();
  const { versions, checkSkills, checkingSkills, lastChecked } = maintenance;
  const [query, search] = useState("");
  const [filter, set] = useState("all");
  const filters: [string, string, (v: SkillVersion) => boolean][] = [
    ["all", t("Tous les skills", "All skills"), () => true],
    ["new", t("Mises à jour", "Updates"), (v) => v.state === "update"],
    ["pending", t("À associer", "To link"), (v) => ["unlinked", "candidate"].includes(v.state)],
    ["check", t("À examiner", "Review"), (v) => ["error", "modified", "removed"].includes(v.state)],
    ["auto", t("Automatiques", "Automatic"), (v) => v.automatic],
  ];
  const priority = [
    "update",
    "modified",
    "candidate",
    "error",
    "removed",
    "updated",
    "unchecked",
    "current",
    "unlinked",
  ];
  const show = versions
    .filter(
      (v) =>
        filters.find((f) => f[0] === filter)![2](v) &&
        [v.slug, v.source?.repo].join(" ").toLowerCase().includes(query.toLowerCase()),
    )
    .sort(
      (a, b) =>
        Number(b.slug === selectedSlug) - Number(a.slug === selectedSlug) ||
        priority.indexOf(a.state) - priority.indexOf(b.state) ||
        a.slug.localeCompare(b.slug),
    );
  return (
    <div className="split organize">
      <aside className="rail organizer-rail">
        <button className="text-button go-back" onClick={() => navigate("skills")}>
          <ArrowLeft size={16} />
          {t("Mes skills", "My skills")}
        </button>
        <h1>{t("Versions", "Versions")}</h1>
        <SearchBox value={query} onChange={search} placeholder={t("Skill ou dépôt", "Skill or repository")} />
        <div className="filter-choices">
          {filters.map(([id, title, match]) => (
            <button key={id} aria-pressed={filter === id} onClick={() => set(id)}>
              {title}
              <small>{versions.filter(match).length}</small>
            </button>
          ))}
        </div>
        <footer>
          <Switch
            label={t("Vérification automatique", "Automatic checks")}
            checked={settings.checkSkillUpdates}
            disabled={checkingSkills}
            onChange={(checkSkillUpdates) =>
              void save({ checkSkillUpdates }).catch((e) => notify(errorMessage(e), true))
            }
          />
          <small>
            {settings.checkSkillUpdates
              ? t("Au lancement, puis toutes les 6 heures", "At startup, then every 6 hours")
              : t("Vérification manuelle", "Manual checks")}
          </small>
          <button className="btn" disabled={checkingSkills} onClick={() => void checkSkills()}>
            <RefreshCw size={15} />
            {checkingSkills ? t("Vérification…", "Checking…") : t("Vérifier maintenant", "Check now")}
          </button>
        </footer>
      </aside>
      <section className="reading collection">
        <h2>{t("Sources et mises à jour", "Sources and updates")}</h2>
        <p>
          {t(
            "Skeel sauvegarde chaque version remplacée et préserve les modifications locales.",
            "Skeel backs up each replaced version and protects local edits.",
          )}
        </p>
        {!!lastChecked && (
          <small>
            {t("Dernière vérification", "Last checked")} ·{" "}
            {lastChecked.toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit" })}
          </small>
        )}
        <div className="versions-list">
          {show.map((row) => (
            <VersionRow row={row} key={row.slug + row.digest} />
          ))}
          {!show.length && (
            <p className="empty-note">
              {t("Aucun skill dans cette sélection.", "No skills in this selection.")}
            </p>
          )}
        </div>
      </section>
    </div>
  );
}
