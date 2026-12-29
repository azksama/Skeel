import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, ChevronRight, Minus } from "lucide-react";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { displayPath, editorName, useWorkspace } from "../lib/workspace";
import EditorIcon from "./EditorIcon";
import type { ImportReport } from "../types";
import { Switch } from "./ui";

export function Checkbox({ label, checked, partial = false, onChange, disabled }: {
  label: string;
  checked: boolean;
  partial?: boolean;
  onChange: (value: boolean) => void;
  disabled?: boolean;
}) {
  const box = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    if (box.current) box.current.indeterminate = partial;
  });
  return (
    <span className="check-box">
      <input ref={box} type="checkbox" checked={checked} aria-label={label}
        onChange={(e) => onChange(e.target.checked)} disabled={disabled} />
      {partial ? <Minus size={13} /> : checked && <Check size={13} />}
    </span>
  );
}

export function useSources(overwrite = false) {
  const { harnesses } = useWorkspace();
  const [choices, setChoices] = useState<Map<string, boolean>>(new Map());
  const groups = useMemo(() => {
    const paths = new Set<string>();
    const slugs = new Set<string>();
    return harnesses.map((h) => {
      const items = h.discoveredSkills.flatMap((source) => {
        if (paths.has(source.sourcePath)) return [];
        paths.add(source.sourcePath);
        const duplicate = slugs.has(source.slug);
        slugs.add(source.slug);
        return [{ ...source, duplicate }];
      });
      return { id: h.id, name: editorName(h), path: h.skillsDirs.map(displayPath).join(" · "), items };
    }).filter((group) => group.items.length);
  }, [harnesses]);
  const all = groups.flatMap((group) => group.items);
  const selected = new Set(all.filter((s) => (overwrite || !s.alreadyInStore)
    && (choices.get(s.sourcePath) ?? !s.duplicate)).map((s) => s.sourcePath));

  function choose(paths: string[], checked: boolean) {
    setChoices((previous) => {
      const next = new Map(previous);
      for (const path of paths) next.set(path, checked);
      return next;
    });
  }

  return {
    groups, all, selected, choose, overwrite,
    conflicting: overwrite && new Set(all.filter((s) => selected.has(s.sourcePath)).map((s) => s.slug)).size < selected.size,
    scope: groups.filter((g) => g.items.some((s) => selected.has(s.sourcePath))).length,
  };
}

export function SourceGroups({ sources, compact = false, disabled }: {
  sources: ReturnType<typeof useSources>;
  compact?: boolean;
  disabled?: boolean;
}) {
  const { t, count } = useI18n();
  const { groups, selected, choose, overwrite } = sources;
  const [expanded, setExpanded] = useState<string[]>(!compact && groups[0] ? [groups[0].id] : []);

  if (groups.length === 0) return <p className="empty-note">{t("Aucune source détectée.", "No sources found.")}</p>;
  return (
    <div className={compact ? "sources compact" : "sources"}>
      {groups.map((group) => {
        const open = expanded.includes(group.id);
        const paths = group.items.filter((s) => !s.alreadyInStore || overwrite).map((s) => s.sourcePath);
        const n = paths.filter((path) => selected.has(path)).length;
        const all = n === group.items.length;
        const some = n > 0;
        const Chevron = open ? ChevronDown : ChevronRight;
        return (
          <section className="source-group" key={group.id}>
            <div className="source-heading">
              <Checkbox checked={all} partial={some && !all} label={group.name}
                disabled={disabled || !paths.length}
                onChange={() => choose(paths, n < paths.length)} />
              <button type="button" className="source-expand" aria-expanded={open}
                onClick={() => setExpanded(open ? expanded.filter((id) => id !== group.id) : [...expanded, group.id])}>
                <EditorIcon id={group.id} />
                <span className="source-info"><strong className="ellipsis">{group.name}</strong>
                  {!compact && <code title={group.path} className="ellipsis">{group.path}</code>}
                </span>
                <span>{compact ? count(n, "skill") : `${n} ${t("sur", "of")} ${group.items.length}`}</span>
                <Chevron size={16} />
              </button>
            </div>
            {open && <div className="source-children">
              {group.items.map((skill) => (
                <label key={skill.sourcePath} title={skill.sourcePath}>
                  <Checkbox label={skill.slug} checked={selected.has(skill.sourcePath)}
                    disabled={disabled || (skill.alreadyInStore && !overwrite)}
                    onChange={(on) => choose([skill.sourcePath], on)} />
                  <code className="ellipsis">{skill.slug}</code>
                  {skill.alreadyInStore || skill.duplicate
                    ? <span className="tag">{skill.alreadyInStore ? t("Déjà importé", "Already imported") : t("Doublon", "Duplicate")}</span>
                    : <span className="ellipsis">{skill.isDirectory ? t("Dossier", "Folder") : "Markdown"}</span>}
                </label>
              ))}
            </div>}
          </section>
        );
      })}
    </div>
  );
}

export function DeleteSources({ disabled, onSaving }: { disabled: boolean; onSaving: (busy: boolean) => void }) {
  const { t } = useI18n();
  const { settings, save, notify } = useWorkspace();
  const enabled = settings.deleteSourcesOnImport;
  return <Switch label={t("Supprimer les sources après copie vérifiée", "Delete sources after verifying copies")}
    checked={enabled} disabled={disabled} onChange={async (checked) => {
      onSaving(true);
      try {
        await save({ deleteSourcesOnImport: checked });
      } catch (e) {
        notify(errorMessage(e), true);
      } finally {
        onSaving(false);
      }
    }}
    description={enabled
      ? <span className="warning">{t("Les dossiers d’origine seront supprimés, y compris les fichiers exclus de la copie.",
        "Original folders will be deleted, including files excluded from the copy.")}</span>
      : t("Vos fichiers d’origine resteront dans leurs dossiers actuels.", "Your original files will stay in their current folders.")} />;
}

export function Report({ report }: { report: ImportReport }) {
  const { t } = useI18n();
  return (
    <details className="report" open={report.errorCount > 0}>
      <summary>
        {t("Importés", "Imported")} {report.importedCount} · {t("Ignorés", "Skipped")} {report.skippedCount} · {t("Sources supprimées", "Deleted sources")} {report.deletedCount} · {t("Erreurs", "Errors")} {report.errorCount}
      </summary>
      {report.items.map((item) => (
        <div key={item.sourcePath}>
          <code>{item.sourcePath}</code>
          <p>{errorMessage(item.message)} {item.deletedSource && t("Source supprimée.", "Source deleted.")}</p>
        </div>
      ))}
    </details>
  );
}
