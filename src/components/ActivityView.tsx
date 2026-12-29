import { useEffect, useRef, useState } from "react";
import { ChevronRight, RefreshCw, RotateCcw, SquareTerminal } from "lucide-react";
import { getTokenMetrics, resetTokenMetrics } from "../api/tauri";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useWorkspace } from "../lib/workspace";
import type { TokenMetrics } from "../types";
import { Autostart, Connections } from "./ui";
import ApiSavings from "./ApiSavings";
import SavingsChart from "./SavingsChart";

export default function ActivityView() {
  const { t, language, number, percent } = useI18n();
  const { refreshStatus, editors, navigate, showSettings, status } = useWorkspace();
  const [metrics, setMetrics] = useState<TokenMetrics>();
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const request = useRef(0);

  async function load(reset = false) {
    const id = ++request.current;
    setBusy(true);
    setError("");
    try {
      const data = await (reset ? resetTokenMetrics() : getTokenMetrics());
      if (id === request.current) setMetrics(data);
    } catch (e) {
      if (id === request.current) setError(errorMessage(e));
    } finally {
      if (id === request.current) {
        setBusy(false);
        setConfirm(false);
      }
    }
  }
  useEffect(() => {
    void load();
    return () => { ++request.current; };
  }, []);

  const divisions = metrics?.baselineTokens ? Math.round(metrics.consumedTokens * 60 / metrics.baselineTokens) : 0;
  const counter = number(metrics?.savedTokens ?? 0);
  const condensed = counter.length > 9;

  return (
    <div className="split">
      <aside className="rail metrics">
        <h2>{t("Tokens économisés", "Tokens saved")}</h2>
        <p>{t("Estimation depuis la dernière remise à zéro", "Estimated since the last reset")}</p>
        {metrics && <>
          <div className="big-counter" title={counter}>
            {condensed ? new Intl.NumberFormat(language, { notation: "compact", maximumFractionDigits: 2 }).format(metrics.savedTokens) : counter}
          </div>
          <div className="saving-ratio">
            {metrics.savedTokens > 0 && <>−{percent(metrics.savingsPercent)} {t("par rapport au chargement intégral", "vs. full load")}</>}
            {!metrics.totalCalls && t("En attente du premier appel MCP", "Waiting for the first MCP call")}
          </div>
          <ApiSavings metrics={metrics} />
          {!!metrics.legacySavedTokens && <small className="legacy-savings">
            {t("Dont {n} tokens estimés avec l’ancien calcul par appel. Ces économies peuvent être surestimées.",
              "Includes {n} tokens from the earlier per-call calculation. These savings may be overstated.",
              { n: number(metrics.legacySavedTokens) })}
          </small>}
          <div className="metrics-comparison">
            <div className="row">
              <span>{t("Chargement intégral estimé", "Estimated full load")}</span>
              <code>{number(metrics.baselineTokens)}</code>
            </div>
            <div className={metrics.baselineTokens ? "divisions measured" : "divisions"} aria-hidden="true">
              {Array.from({ length: 60 }, (_, i) => <span key={i} className={i < divisions ? "used" : ""} />)}
            </div>
            <div className="row">
              <h4>{t("Tokens consommés", "Tokens consumed")}</h4>
              <strong>{number(metrics.consumedTokens)}</strong>
            </div>
            <div className="row">
              <span>{t("Appels MCP", "MCP calls")}</span>
              <code>{number(metrics.totalCalls)}</code>
            </div>
          </div>
          <p className="method" title={metrics.estimationMethod}>
            {t("Comptage local estimé (caractères / 4) — distinct de la facturation fournisseur",
              "Local estimate (characters / 4) — separate from provider billing")}
          </p>
          <p>{t("Taille de la bibliothèque", "Total library size")} · {number(metrics.storeFullLoadTokens)} tokens</p>
          <footer>
            {confirm ? <div className="inline-confirm">
              <strong>{t("Effacer les compteurs d’activité ?", "Clear activity counters?")}</strong>
              <div className="actions">
                <button className="text-button" disabled={busy} onClick={() => setConfirm(false)}>{t("Annuler", "Cancel")}</button>
                <button className="btn destructive" disabled={busy} onClick={() => void load(true)}>{t("Confirmer", "Confirm")}</button>
              </div>
            </div> : <div className="actions">
              <button type="button" className="btn" disabled={busy} onClick={() => setConfirm(true)}>
                <RotateCcw size={16} />{t("Réinitialiser", "Reset")}
              </button>
              {metrics.updatedAt && <small>{new Date(metrics.updatedAt).toLocaleString(language, {
                dateStyle: "short", timeStyle: "short",
              })}</small>}
            </div>}
          </footer>
        </>}
      </aside>
      <section className="reading activity">
        <header className="row">
          <h2>{t("Activité du serveur", "Server activity")}</h2>
          <button type="button" className="text-button" disabled={busy}
            onClick={() => { void load(); void refreshStatus(); }}>
            <RefreshCw size={15} />{t("Rafraîchir", "Refresh")}
          </button>
        </header>
        {error && <p role="alert">{error}</p>}
        {metrics && <SavingsChart metrics={metrics} />}
        <footer>
          <div className="row activity-summary">
            <small>{number(status.skillsCount)} {t("Skills", "Skills")} · {t("Éditeurs connectés", "Connected editors")} {number(editors.filter(e => e.mcpInstalled).length)}</small>
            <button type="button" className="text-button" onClick={() => navigate("playground")}>
              <SquareTerminal size={16} />{t("Playground","Playground")}
            </button>
          </div>
          <button type="button" className="row connections-link" onClick={showSettings}>
            <h3>{t("Connexions MCP et démarrage", "MCP connections and startup")}</h3><ChevronRight size={17} />
          </button>
          <Connections compact />
          <Autostart mode="compact" />
        </footer>
      </section>
    </div>
  );
}
