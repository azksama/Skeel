import { useEffect, useMemo, useState } from "react";
import { ArrowRight, ArrowUpRight, ChevronRight, Copy, FolderInput, Library, RefreshCw } from "lucide-react";
import { getTokenMetrics } from "../api/tauri";
import { useI18n } from "../lib/i18n";
import { dollars, estimateApiCost, pricing } from "../lib/pricing";
import { copiesIn } from "../lib/maintenance";
import { useWorkspace } from "../lib/workspace";
import type { TokenMetrics } from "../types";
import { skillIcon } from "./SkillsView";

export default function HomeView() {
  const { t, number, count, percent, language } = useI18n();
  const {
    status,
    settings,
    skills,
    harnesses,
    navigate,
    selectSkill,
    showSettings,
    maintenance,
    libraryReady,
    refreshStatus,
  } = useWorkspace();
  const { versions, checkingSkills, lastChecked, appUpdate, showOffer } = maintenance;
  const [metrics, setMetrics] = useState<TokenMetrics>();
  const [error, setError] = useState(false);
  useEffect(() => {
    let live = true;
    async function read() {
      if (document.hidden) return;
      try {
        const data = await getTokenMetrics(true);
        if (live) {
          setMetrics(data);
          setError(false);
        }
      } catch {
        if (live) setError(true);
      }
    }
    void read();
    const timer = setInterval(() => {
      void read();
      if (!document.hidden) void refreshStatus();
    }, 10000);
    window.addEventListener("focus", read);
    return () => {
      live = false;
      clearInterval(timer);
      window.removeEventListener("focus", read);
    };
  }, [refreshStatus]);
  const recent = useMemo(
    () => [...skills].sort((a, b) => b.installedAt.localeCompare(a.installedAt)).slice(0, 4),
    [skills],
  );
  const active = status.running;
  const total = metrics?.baselineTokens || 0;
  const fallback = pricing(settings);
  const cost = metrics && estimateApiCost(metrics, fallback);
  const model = cost?.remaining
    ? t("Référence", "Reference") + " · " + (fallback.name || t("Tarif personnalisé", "Custom price"))
    : cost?.reported.map((r) => r.name).join(", ");
  const value = (n: number | undefined) => {
    if (n === undefined) return "—";
    return n >= 10000000
      ? new Intl.NumberFormat(language, { notation: "compact", maximumFractionDigits: 2 }).format(n)
      : number(n);
  };
  const exact = (n: number | undefined) => (n === undefined ? "" : number(n));
  const known = versions.filter((v) => v.state === "update").length;
  const changes = versions.filter((v) => v.state === "modified").length;
  const copies = new Set(
    copiesIn(harnesses)
      .filter((s) => s.copyState !== "nameOnly")
      .map((s) => s.storedSlug),
  ).size;
  const shortcuts = [
    {
      icon: RefreshCw,
      label: t("Mises à jour", "Updates"),
      view: "updates",
      detail: checkingSkills
        ? t("Vérification en cours…", "Checking…")
        : known
          ? t(
              known > 1 ? "{n} versions disponibles sur GitHub" : "{n} version disponible sur GitHub",
              "GitHub updates · {n}",
              { n: number(known) },
            )
          : changes
            ? t("Modifications locales à examiner", "Review local changes")
            : lastChecked
              ? t("Consulter les sources et les versions", "View sources and versions")
              : t("Vérifier les versions sur GitHub", "Check GitHub versions"),
    },
    {
      icon: Copy,
      label: t("Copies locales", "Local copies"),
      view: "copies",
      detail: copies
        ? t(
            copies > 1
              ? "{skills} aussi présents dans les éditeurs"
              : "{skills} aussi présent dans un éditeur",
            "{skills} also in editors",
            { skills: count(copies, "skill") },
          )
        : t("Repérer les fichiers encore dans les éditeurs", "Locate files still in your editors"),
    },
    {
      icon: FolderInput,
      label: t("Importer des skills", "Import skills"),
      view: "import",
      detail: t("Depuis un éditeur ou un projet", "From an editor or project"),
    },
  ] as const;
  return (
    <div className="home-page">
      <h1 className="sr-only">{t("Accueil", "Home")}</h1>
      <section className="overview" aria-label={t("Activité estimée", "Estimated activity")}>
        <div className="overview-inner">
          <button className="stat" onClick={() => navigate("activity")}>
            <span>
              {t("Tokens économisés", "Tokens saved")}
              <ArrowUpRight size={16} />
            </span>
            <strong title={exact(metrics?.savedTokens)}>{value(metrics?.savedTokens)}</strong>
            <small title={model}>
              {error
                ? t("Mesure indisponible", "Metrics unavailable")
                : total && metrics && cost
                  ? <>{percent(metrics.savingsPercent)} · <b className="home-cost">≈ {dollars(cost.amount, language)}</b> {metrics.legacySavedTokens ? t("ancien calcul inclus", "incl. earlier estimate") : t("au tarif API", "at API rates")}</>
                  : t("Estimation après le premier appel", "Estimated after the first call")}
            </small>
          </button>
          <button className="stat" onClick={() => navigate("activity")}>
            <span>
              {t("Tokens utilisés", "Tokens used")}
              <ArrowUpRight size={16} />
            </span>
            <strong title={exact(metrics?.consumedTokens)}>{value(metrics?.consumedTokens)}</strong>
            <small>
              {metrics
                ? t(metrics.totalCalls > 1 ? "{n} appels MCP" : "{n} appel MCP", "MCP calls · {n}", {
                    n: number(metrics.totalCalls),
                  })
                : "—"}
            </small>
          </button>
          <button className="stat server-stat" onClick={showSettings}>
            <span>
              {t("Serveur MCP", "MCP server")}
              <ArrowUpRight size={16} />
            </span>
            <strong>
              <i className={active ? "dot active" : "dot"} />
              {active ? t("Actif", "Active") : t("Inactif", "Offline")}
            </strong>
            <code>{status.httpUrl.replace(/^https?:\/\//, "").split("/")[0]}</code>
          </button>
          <div
            className="token-scale"
            title={t(
              "Économie estimée par rapport au chargement intégral",
              "Estimated savings vs full context",
            )}
          >
            <div style={{ width: Math.max(0, Math.min(100, metrics?.savingsPercent || 0)) + "%" }} />
          </div>
        </div>
      </section>
      <div className="home-columns">
        <section>
          <header className="row">
            <h2>{t("Derniers ajouts", "Recently added")}</h2>
            <button type="button" className="text-button" onClick={() => navigate("skills")}>
              {t("Mes skills", "My skills")} · {number(libraryReady ? skills.length : status.skillsCount)}{" "}
              <ArrowRight size={16} />
            </button>
          </header>
          {recent.map((s) => {
            const Icon = skillIcon(s.slug);
            return (
              <button
                type="button"
                className="home-item"
                key={s.slug}
                onClick={() => {
                  selectSkill(s.slug);
                  navigate("skills");
                }}
              >
                <Icon size={20} />
                <span>
                  <strong className="ellipsis">{s.slug}</strong>
                  <span className="ellipsis">{s.description || s.name}</span>
                </span>
                {s.tags.length > 0 && <code className="ellipsis">{s.tags[0]}</code>}
                <ChevronRight size={16} />
              </button>
            );
          })}
          {libraryReady && !recent.length && (
            <div className="home-empty">
              <h3>{t("Tous vos skills. Moins de tokens.", "All your skills. Fewer tokens.")}</h3>
              <p>
                {t(
                  "Ajoutez vos skills une fois. Vos agents ne chargent que les instructions utiles à la tâche.",
                  "Add your skills once. Your agents load just the instructions needed for the task.",
                )}
              </p>
              <button className="text-button" onClick={() => navigate("import")}>
                {t("Importer depuis mes éditeurs", "Import from my editors")} <ArrowRight size={16} />
              </button>
            </div>
          )}
        </section>
        <section className="shortcuts">
          <header className="row">
            <h2>{t("Accès rapide", "Quick access")}</h2>
          </header>
          {shortcuts.map(({ icon: Icon, label, view, detail }) => (
            <button type="button" className="home-item" key={view} onClick={() => navigate(view)}>
              <Icon size={20} />
              <span>
                <strong>{label}</strong>
                <span>{detail}</span>
              </span>
              <ArrowUpRight size={16} />
            </button>
          ))}
          <button type="button" className="btn primary" onClick={() => navigate("catalog")}>
            <Library size={16} />
            {t("Parcourir le catalogue", "Browse catalog")}
          </button>
          {appUpdate?.latest && (
            <button className="text-button new-version" onClick={() => showOffer(true)}>
              Skeel {appUpdate.latest} · {t("Installer", "Install")} <ArrowRight size={14} />
            </button>
          )}
        </section>
      </div>
    </div>
  );
}
