import { useEffect, useRef, useState } from "react";
import {
  Accessibility, ArrowUpRight, BookOpen, Braces, FileBox, FileCode, FilePlus2, FileSearch,
  FileText, FolderInput, FolderOpen, GitPullRequest, Plus, Trash2,
} from "lucide-react";
import { readSkillFile, uninstallSkill } from "../api/tauri";
import { errorMessage, formatBytes } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { displayPath, skillFiles, useWorkspace } from "../lib/workspace";
import type { SkillMeta, SkillReadResult } from "../types";
import InstallSkill from "./InstallSkill";
import { CollectionFilter, collectionGroups } from "./Collections";
import { LibraryLinks } from "./VersionsView";
import { copiesIn } from "../lib/maintenance";
import Markdown from "./Markdown";
import { Choices, CopyButton, SearchBox } from "./ui";
import { EmptyIllustration } from "./SkeelLogo";

export function skillIcon(slug: string) {
  if (/accessib|a11y/.test(slug)) return Accessibility;
  if (/api|json|code/.test(slug)) return Braces;
  if (/docker|container/.test(slug)) return FileBox;
  if (/git|review/.test(slug)) return GitPullRequest;
  if (/pdf|search/.test(slug)) return FileSearch;
  if (/readme|doc/.test(slug)) return BookOpen;
  return FileText;
}

function SkillReader({ skill }: { skill: SkillMeta }) {
  const { t, language, count, number } = useI18n();
  const { refresh, selectSkill, notify, navigate, maintenance, harnesses } = useWorkspace();
  const version = maintenance.versions.find(v => v.slug === skill.slug);
  const copies = copiesIn(harnesses).filter(s=>s.storedSlug===skill.slug && s.copyState!=="nameOnly");
  const inferred = new Set(skill.inferredTags ?? []);
  const files = skillFiles(skill);
  const [path, setPath] = useState(files[0]);
  const [file, setFile] = useState<SkillReadResult>();
  const [error, setError] = useState("");
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [raw, setRaw] = useState(false);
  const groups = [...new Set(files.map((entry) => entry.includes("/") ? entry.split("/")[0] + "/" : entry))];
  const currentGroup = path.includes("/") ? path.split("/")[0] + "/" : path;
  const siblings = files.filter((entry) => currentGroup.endsWith("/") && entry.startsWith(currentGroup));
  const content = file?.path === path ? file.content : undefined;
  const isMarkdown = /\.md$/i.test(path);
  const overview = path.endsWith("/");
  const filePath = (relative: string) => skill.path.includes("\\")
    ? skill.path + "\\" + relative.replaceAll("/", "\\") : skill.path + "/" + relative;

  useEffect(() => {
    let cancelled = false;
    setError("");
    setRaw(false);
    setFile(undefined);
    if (path.endsWith("/")) return;
    void readSkillFile(skill.slug, path).then((next) => {
      if (!cancelled) setFile(next);
    }).catch((e) => { if (!cancelled) setError(errorMessage(e)); });
    return () => { cancelled = true; };
  }, [skill, path]);

  async function remove() {
    setBusy(true);
    try {
      const result = await uninstallSkill(skill.slug);
      if (result.removed) {
        selectSkill(null);
        await refresh();
        notify(t("Skill supprimé de la bibliothèque.", "Skill removed from library."));
      }
    } catch (e) {
      notify(errorMessage(e), true);
    } finally {
      setBusy(false);
      setConfirm(false);
    }
  }

  return (
    <section className="reading reader">
      <header className="row reader-header">
        <code className="ellipsis" title={skill.path}>{skill.slug}</code>
        <div className="actions">
          <button type="button" className="text-button destructive" onClick={() => setConfirm(true)}>
            <Trash2 size={16} />{t("Supprimer", "Delete")}
          </button>
          <CopyButton value={overview ? siblings.join("\n") : content ?? ""} disabled={!overview && content === undefined} />
        </div>
      </header>
      <div className="reader-meta">
        <button className="text-button" title={version?.source?.repo}
          onClick={() => {selectSkill(skill.slug);navigate("updates");}}>
          {version?.state==="update" ? t("Nouvelle version","Update available") : t("Source et version","Source and version")}
          <ArrowUpRight size={14}/>
        </button>
        {!!copies.length && <button className="text-button" onClick={()=>{selectSkill(skill.slug);navigate("copies")}}>
          {t("Copies locales","Local copies")} · {copies.length}</button>}
        {skill.tags.filter(tag => !inferred.has(tag)).map(tag => <span className="tag" key={tag}>{tag}</span>)}
        {!!inferred.size && <span className="inferred" title={t("Tags proposés par le modèle local","Suggested by the local model")}>
          {t("IA locale","Local AI")} · {[...inferred].join(" · ")}
        </span>}
      </div>
      {confirm && <div className="notice inline-confirm">
        <strong>{t("Supprimer « {slug} » et tous ses fichiers de Skeel ?", "Delete “{slug}” and its files from Skeel?",{slug:skill.slug})}</strong>
        <div className="actions">
          <button type="button" className="text-button" disabled={busy} onClick={() => setConfirm(false)}>{t("Annuler", "Cancel")}</button>
          <button type="button" className="btn destructive" disabled={busy} onClick={() => void remove()}>{t("Confirmer", "Confirm")}</button>
        </div>
      </div>}
      <Choices variant="tabs" label={t("Fichiers du skill", "Skill files")} value={currentGroup}
        options={groups.map((group) => [group, group])}
        onChange={(group) => setPath(group.endsWith("/") && group !== "references/"
          ? files.find((entry) => entry.startsWith(group))! : group)} />
      {!overview && siblings.length > 1 && <Choices variant="tabs" label={currentGroup} value={path}
        options={siblings.map((entry) => [entry, entry.slice(currentGroup.length)])} onChange={setPath} />}
      <div key={path} className="file-content">
        {overview ? <div className="references">
          <h2>{t("Fichiers de référence", "Reference files")}</h2>
          <p>{count(siblings.length, "document")} · {skill.name}</p>
          {siblings.map((entry) => (
            <div className="row" key={entry}>
              <button type="button" onClick={() => setPath(entry)}>
                <FileText size={20} /><code>{entry.slice(currentGroup.length)}</code>
              </button>
              <CopyButton value={filePath(entry)} iconOnly label={t("Copier le chemin", "Copy path") + " · " + entry} />
            </div>
          ))}
        </div> : error ? <p role="alert">{error}</p> : content === undefined ? <p>{t("Lecture…", "Reading…")}</p>
          : isMarkdown && !raw ? <Markdown source={content} fallbackTitle={skill.name} />
            : <>
              <h3 className="file-name"><FileCode size={20} />{path.split("/").pop()}</h3>
              <pre className="script">{content}</pre>
            </>}
      </div>
      <footer className="file-footer">
        <code className="ellipsis" title={filePath(path)}>{displayPath(skill.path) + "/" + path}</code>
        {file && file.path === path && <span className="file-cost">· {formatBytes(file.sizeBytes, language)} · {t("≈ {n} tokens", "≈ {n} tokens", { n: number(file.estimatedTokens) })}</span>}
        {isMarkdown && <button className="text-button" type="button" onClick={() => setRaw(!raw)}>
          {raw ? t("Lecture", "Preview") : t("Texte brut", "Raw text")}
        </button>}
        {skill.source && <span className="ellipsis" title={skill.source}>{displayPath(skill.source)}</span>}
      </footer>
    </section>
  );
}

export default function SkillsView() {
  const { t, number, count } = useI18n();
  const { skills, settings, maintenance, status, navigate, selectedSlug, selectSkill } = useWorkspace();
  const [group, setGroup] = useState("");
  const groups = collectionGroups(skills, maintenance.versions, settings.collections ?? []);
  const activeGroup = groups.find((g) => g.id === group);
  const members = activeGroup && new Set(activeGroup.slugs);
  const [query, setQuery] = useState("");
  const [installing, setInstalling] = useState(false);
  const search = useRef<HTMLInputElement>(null);
  const selectedRow = useRef<HTMLButtonElement>(null);
  const terms = query.toLowerCase().trim().split(/\s+/);
  const matches = skills.filter((skill) => {
    if (members && !members.has(skill.slug)) return false;
    const text = [skill.slug, skill.name, skill.description, skill.author, ...skill.tags].join(" ").toLowerCase();
    return terms.every((term) => text.includes(term));
  });
  const selected = matches.find((s) => s.slug === selectedSlug) ?? matches[0];

  useEffect(() => {
    function focusSearch(e: KeyboardEvent) {
      if (!document.querySelector("dialog[open]") && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        search.current?.select();
      }
    }
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, []);
  useEffect(() => {
    selectedRow.current?.scrollIntoView({ block: "nearest" });
  }, [selected?.slug, query]);

  return (
    <div className="split">
      <aside className="rail library">
        <header className="row">
          <h2>{t("Bibliothèque", "Library")} <span>{number(skills.length)}</span></h2>
          {skills.length > 0 && <button type="button" className="btn primary" onClick={() => setInstalling(true)}>
            <Plus size={16} />{t("Installer", "Install")}
          </button>}
        </header>
        {skills.length > 0 && <LibraryLinks />}
        {skills.length ? <>
          <CollectionFilter groups={groups} active={activeGroup} onChange={(id) => { setGroup(id); setQuery(""); }} />
          <SearchBox value={query} onChange={setQuery} inputRef={search} shortcut="Ctrl K"
            placeholder={t("Rechercher un skill", "Search skills")} />
          <div className="skill-list">
            {matches.map((skill) => {
              const Icon = skillIcon(skill.slug);
              const active = selected.slug === skill.slug;
              return (
                <button key={skill.slug} type="button" className="skill-row" aria-pressed={active}
                  title={skill.name + "\n" + skill.description} ref={active ? selectedRow : null}
                  onClick={() => selectSkill(skill.slug)}>
                  <Icon size={19} />
                  <strong className="ellipsis">{skill.slug}</strong>
                  <small className="skill-weight">
                    <b title={t("Taille estimée de SKILL.md, hors références", "Estimated SKILL.md size, excluding references")}>
                      {t("≈ {n} tokens", "≈ {n} tokens", { n: number(skill.estimatedTokens) })}
                    </b>
                    {count(skillFiles(skill).length, "fichier", "file")}
                  </small>
                  <span className="ellipsis">{skill.description || skill.name}</span>
                </button>
              );
            })}
            {!matches.length && <p className="empty-note">{t("Aucun résultat", "No results")}</p>}
          </div>
        </> : <div className="empty-art">
          <EmptyIllustration />
          <p>{t("Aucun skill installé", "No skills installed")}</p>
        </div>}
        <footer className="store-path">
          <FolderOpen size={16} />
          <code className="ellipsis" title={status.storePath}>{displayPath(status.storePath)}</code>
          <CopyButton value={status.storePath} label={t("Copier le chemin du dossier", "Copy folder path")} iconOnly />
        </footer>
      </aside>
      {selected ? <SkillReader key={selected.slug} skill={selected} /> : skills.length > 0 ? (
        <section className="reading empty-library">
          <h2>{t("Aucun skill ne correspond à la recherche.", "No skills match this search.")}</h2>
          <button type="button" className="btn" onClick={() => { setQuery(""); setGroup(""); }}>{t("Effacer la recherche", "Clear search")}</button>
        </section>
      ) : (
        <section className="reading empty-library">
          <h1>{t("Ajoutez votre premier skill", "Add your first skill")}</h1>
          <p>{t("Un skill regroupe des instructions et des fichiers que votre agent peut consulter à la demande.",
            "A skill contains instructions and files that your agent can access on demand.")}</p>
          <h3>{t("Vous utilisez déjà des skills dans vos éditeurs ?", "Already using skills in your editors?")}</h3>
          <p>{t("Choisissez les dossiers à copier dans votre bibliothèque locale.", "Choose folders to copy into your local library.")}</p>
          <button className="btn primary" type="button" onClick={() => navigate("import")}>
            <FolderInput size={16} />{t("Importer depuis vos éditeurs", "Import from your editors")}
          </button>
          <hr />
          <button className="action-link" type="button" onClick={() => setInstalling(true)}>
            <FilePlus2 size={21} />
            <span><strong>{t("Installer un skill", "Install a skill")}</strong>
              <span>{t("Depuis un fichier Markdown, une archive ZIP, un dossier ou une URL.",
                "From a Markdown file, ZIP archive, folder or URL.")}</span>
            </span>
            <ArrowUpRight size={17} />
          </button>
        </section>
      )}
      {installing && <InstallSkill onClose={() => setInstalling(false)} onInstalled={(slug) => {
        setGroup("");
        setQuery("");
        selectSkill(slug);
        setInstalling(false);
      }} />}
    </div>
  );
}
