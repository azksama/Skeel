import { useState } from "react";
import { ArrowRight, Check, Plus } from "lucide-react";
import { installSkill } from "../api/tauri";
import all from "../catalog.json";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { githubUrl } from "../lib/maintenance";
import { useWorkspace } from "../lib/workspace";
import { SearchBox } from "./ui";

export default function CatalogView() {
  const { t } = useI18n();
  const { skills, selectSkill, navigate, refresh, notify, maintenance, showIntegrations } = useWorkspace();
  const [query, search] = useState("");
  const [category, select] = useState("all");
  const [busy, setBusy] = useState("");
  const categories = [
    ["all", t("Tous les skills", "All skills")],
    ["dev", t("Développement", "Development")],
    ["design", t("Design", "Design")],
    ["test", t("Tests", "Testing")],
    ["docs", t("Documentation", "Documents")],
    ["android", "Android"],
  ];
  const entries = all.filter(
    (s) =>
      (category === "all" || category === s.category) &&
      query
        .trim()
        .toLowerCase()
        .split(/\s+/)
        .every((word) => [s.slug, s.fr, s.en, t(s.fr, s.en), s.repo].join(" ").toLowerCase().includes(word)),
  );
  async function add(entry: (typeof all)[number]) {
    const source = githubUrl({ ...entry, branch: "HEAD" });
    setBusy(entry.slug);
    try {
      const result = await installSkill({ source, name: entry.slug, overwrite: false });
      selectSkill(result.slug);
      await refresh();
      notify(t("Skill installé", "Skill installed") + " · " + result.slug);
    } catch (e) {
      notify(errorMessage(e), true);
    } finally {
      setBusy("");
    }
  }
  return (
    <div className="split organize">
      <aside className="rail organizer-rail">
        <h1>{t("Catalogue", "Catalog")}</h1>
        <SearchBox value={query} onChange={search} placeholder={t("Rechercher un skill", "Search skills")} />
        <div className="filter-choices">
          {categories.map(([id, text]) => (
            <button key={id} type="button" aria-pressed={category === id} onClick={() => select(id)}>
              {text}
              <small>{id === "all" ? all.length : all.filter((s) => s.category === id).length}</small>
            </button>
          ))}
        </div>
        <footer>
          <small>{t("Sources publiques sur GitHub", "Public GitHub sources")}</small>
          <p>
            {t("Les scripts ne sont pas exécutés à l’installation.", "Installation does not run scripts.")}
          </p>
          <button type="button" className="text-button integration-link" onClick={showIntegrations}>
            {t("Compte GitHub et extensions", "GitHub account and extensions")} <ArrowRight size={14} />
          </button>
        </footer>
      </aside>
      <section className="reading collection">
        <h2>{categories.find(([key]) => key === category)?.[1]}</h2>
        <p>
          {t("Installez un skill dans votre bibliothèque locale.", "Install a skill in your local library.")}
        </p>
        <div className="catalog-list" key={category + query}>
          {entries.map((s) => {
            const match = maintenance.versions.find(
              (v) =>
                v.source?.repo === s.repo &&
                v.source?.path === s.path &&
                !["catalog", "metadata", "partial"].includes(v.kind),
            );
            const installed = skills.find((item) => item.slug === (match?.slug || s.slug));
            return (
              <article className="catalog-entry" key={s.slug}>
                <div>
                  <h3>{s.slug}</h3>
                  <code>{s.repo}</code>
                  <p>{t(s.fr, s.en)}</p>
                </div>
                {installed ? (
                  <button
                    className="text-button installed"
                    onClick={() => {
                      selectSkill(installed.slug);
                      navigate("skills");
                    }}
                  >
                    <Check size={16} />
                    {match || installed.source?.includes(s.repo)
                      ? t("Installé", "Installed")
                      : t("Déjà présent", "Already present")}
                    <ArrowRight size={14} />
                  </button>
                ) : (
                  <button className="btn" type="button" disabled={!!busy} onClick={() => void add(s)}>
                    <Plus size={16} />
                    {busy === s.slug ? t("Installation…", "Installing…") : t("Installer", "Install")}
                  </button>
                )}
              </article>
            );
          })}
          {!entries.length && (
            <p className="empty-note">
              {t("Aucun résultat dans cette catégorie.", "No results in this category.")}
            </p>
          )}
        </div>
      </section>
    </div>
  );
}
