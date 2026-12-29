import { useState } from "react";
import { FolderPlus, Pencil, Trash2 } from "lucide-react";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useWorkspace } from "../lib/workspace";
import type { SkillCollection, SkillMeta, SkillVersion } from "../types";
import { Modal, SearchBox } from "./ui";

type Group = SkillCollection & { id: string; automatic: boolean };
const normalize = (name: string) => name.trim().normalize("NFKC").toLowerCase().replace(/\s+/g, " ");

// Only local evidence. An inferred association is a filter, never permission to update.
export function collectionGroups(skills: SkillMeta[], versions: SkillVersion[], manual: SkillCollection[]) {
  const sources = new Map(versions.filter((v) => v.kind !== "partial").map((v) => [v.slug, v.source?.repo]));
  const installed = new Set(skills.map((s) => s.slug));
  const groups = manual.map((g) => ({ ...g, id: "custom:" + normalize(g.name), automatic: false,
    slugs: g.slugs.filter((s) => installed.has(s)) }));
  const candidates = new Map<string, Group>();
  const add = (kind: string, name: string, slug: string) => {
    const id = kind + ":" + normalize(name);
    const group = candidates.get(id) ?? { id, name, automatic: true, slugs: [] as string[] };
    group.slugs.push(slug);
    candidates.set(id, group);
  };
  for (const skill of skills) {
    const url = skill.source?.match(/^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)(?:\/|$)/i);
    const repo = sources.get(skill.slug) || url?.[1].replace(/\.git$/i, "");
    if (repo) {
      add("repo", repo, skill.slug);
      add("owner", "@" + repo.split("/")[0], skill.slug);
    }
    const author = skill.author?.trim().replace(/^@/, "");
    if (author && !/^(?:unknown|none|null|n\/a|anonymous|-)$/i.test(author)) add("author", author, skill.slug);
  }
  // Prefer the repository name when repo, owner and author describe the same set.
  const seen = new Set<string>();
  for (const prefix of ["repo:", "owner:", "author:"]) {
    for (const group of candidates.values()) {
      if (!group.id.startsWith(prefix) || group.slugs.length < 2) continue;
      const signature = group.slugs.join("\n");
      if (seen.has(signature)) continue;
      seen.add(signature);
      groups.push(group);
    }
  }
  return groups;
}

export function CollectionFilter({ groups, active, onChange }: {
  groups: Group[]; active?: Group; onChange: (id: string) => void;
}) {
  const { t, number } = useI18n();
  const { settings, skills, save } = useWorkspace();
  const [dialog, open] = useState<"new" | "edit">();
  const [name, rename] = useState("");
  const [query, search] = useState("");
  const [members, setMembers] = useState(new Set<string>());
  const [busy, setBusy] = useState(false);
  const [confirm, ask] = useState(false);
  const [error, setError] = useState("");
  const create = t("Créer une collection", "Create collection");
  const edit = t("Modifier la collection", "Edit collection");
  const remove = t("Supprimer la collection", "Delete collection");
  const others = (settings.collections ?? []).filter((c) => dialog !== "edit" || c.name !== active?.name);
  const duplicate = others.some((c) => normalize(c.name) === normalize(name));
  const rows = skills.filter((s) => normalize(s.slug + " " + s.name).includes(normalize(query)));
  const toggle = (slugs: string[], checked: boolean) => {
    const next = new Set(members);
    for (const slug of slugs) {
      if (checked) next.add(slug);
      else next.delete(slug);
    }
    setMembers(next);
  };
  const all = rows.length > 0 && rows.every((s) => members.has(s.slug));
  function start(mode: "new" | "edit") {
    rename(mode === "edit" ? active!.name : "");
    setMembers(new Set(active?.slugs ?? []));
    search("");
    ask(false);
    setError("");
    open(mode);
  }
  async function submit(deleting: boolean) {
    if (busy || (!deleting && (!name.trim() || duplicate || !members.size))) return;
    setBusy(true);
    try {
      const current = { name: name.trim(), slugs: [...members] };
      await save({ collections: deleting ? others : [...others, current] });
      onChange(deleting ? "" : "custom:" + normalize(current.name));
      open(undefined);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  return <>
    <div className="row collection-filter">
      <select aria-label={t("Collections", "Collections")} value={active?.id || ""} onChange={(e) => onChange(e.target.value)}>
        <option value="">{t("Tous les skills", "All skills")}</option>
        {[false, true].map((automatic) => {
          const subset = groups.filter((g) => g.automatic === automatic);
          return subset.length > 0 && <optgroup key={String(automatic)}
            label={automatic ? t("Collections automatiques", "Automatic collections") : t("Mes collections", "My collections")}>
            {subset.map((g) => <option value={g.id} key={g.id}>{g.name} · {number(g.slugs.length)}</option>)}
          </optgroup>;
        })}
      </select>
      {active && !active.automatic && <button type="button" aria-label={edit} title={edit} onClick={() => start("edit")}><Pencil size={16} /></button>}
      <button type="button" aria-label={create} title={create} onClick={() => start("new")}><FolderPlus size={18} /></button>
    </div>
    {dialog && <Modal title={dialog === "new" ? create : edit} busy={busy} onClose={() => open(undefined)} className="install-modal collection-editor">
      <form onSubmit={(e) => { e.preventDefault(); void submit(confirm); }}>
        <h2>{dialog === "new" ? create : edit}</h2>
        {confirm ? <p>{t("Les skills resteront dans la bibliothèque.", "Skills will stay in the library.")} · {active?.name}</p> : <>
          <label className="field">{t("Nom de la collection", "Collection name")}
            <input maxLength={70} value={name} onChange={(e) => rename(e.target.value)} required disabled={busy} />
          </label>
          {duplicate && <p role="alert">{t("Ce nom est déjà utilisé.", "This name is already in use.")}</p>}
          <SearchBox value={query} onChange={search} placeholder={t("Rechercher un skill", "Search skills")} />
          <div className="row">
            <button type="button" className="text-button" disabled={!rows.length || busy}
              onClick={() => toggle(rows.map((s) => s.slug), !all)}>
              {all ? t("Tout désélectionner", "Deselect all") : t("Tout sélectionner", "Select all")}
            </button>
            <small>{number(members.size)} / {number(skills.length)}</small>
          </div>
          <fieldset className="github-choices" disabled={busy}>
            {rows.map((s) => <label key={s.slug}><input type="checkbox" checked={members.has(s.slug)}
              onChange={(e) => toggle([s.slug], e.target.checked)} /><code>{s.slug}</code></label>)}
            {!rows.length && <p>{t("Aucun résultat", "No results")}</p>}
          </fieldset>
        </>}
        {error && <p role="alert">{error}</p>}
        <footer className="row">
          {dialog === "edit" && !confirm && <button aria-label={remove} title={remove} type="button"
            disabled={busy} className="text-button" onClick={() => ask(true)}><Trash2 size={17} /></button>}
          <button type="button" className="text-button" disabled={busy}
            onClick={() => confirm ? ask(false) : open(undefined)}>{t("Annuler", "Cancel")}</button>
          <button type="submit" className={confirm ? "btn destructive" : "btn primary"}
            disabled={busy || (!confirm && (duplicate || !name.trim() || !members.size))}>
            {confirm ? remove : t("Enregistrer", "Save")}
          </button>
        </footer>
      </form>
    </Modal>}
  </>;
}
