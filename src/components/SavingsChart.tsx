import { useState } from "react";
import { dollars, estimateApiCost, pricing } from "../lib/pricing";
import { useWorkspace } from "../lib/workspace";
import { useI18n } from "../lib/i18n";
import type { TokenMetrics, ToolTotals } from "../types";

const empty = (): ToolTotals => ({ calls: 0, savedTokens: 0, consumedTokens: 0 });

function accumulate(totals: ToolTotals, item: ToolTotals) {
  totals.calls += item.calls;
  totals.savedTokens += item.savedTokens;
  for (const [model, amount] of Object.entries(item.savedByModel ?? {})) {
    totals.savedByModel ??= {};
    totals.savedByModel[model] = (totals.savedByModel[model] ?? 0) + amount;
  }
  totals.consumedTokens += item.consumedTokens;
}

function series(metrics: TokenMetrics, range: number) {
  const today = new Date();
  const totals = empty();
  const tools = new Map<string, ToolTotals>();
  const days = Array.from({ length: range }, (_, i) => {
    // Match the native local calendar, including daylight saving changes.
    const date = new Date(today.getFullYear(), today.getMonth(), today.getDate() - range + i + 1, 12);
    const key = [date.getFullYear(), date.getMonth() + 1, date.getDate()]
      .map((n) => String(n).padStart(2, "0")).join("-");
    const day = empty();
    for (const [tool, item] of Object.entries(metrics.daily?.[key] ?? {})) {
      const row = tools.get(tool) ?? empty();
      accumulate(row, item);
      tools.set(tool, row);
      accumulate(day, item);
    }
    accumulate(totals, day);
    return { ...day, date, key };
  });
  return { tools, days, totals };
}

export default function SavingsChart({ metrics }: { metrics: TokenMetrics }) {
  const { t, number, language, percent } = useI18n();
  const [range, setRange] = useState(7);
  const [selected, select] = useState<number>();
  const { days, tools, totals } = series(metrics, range);
  const fallback = pricing(useWorkspace().settings);
  const usd = (item: ToolTotals) => dollars(estimateApiCost(item, fallback).amount, language);
  const scale = Math.max(1, ...days.map((d) => d.savedTokens + d.consumedTokens));
  const last = days.reduce((index, d, i) => d.calls ? i : index, range - 1);
  const index = selected ?? last;
  const current = days[index];
  const saved = t("Économisés", "Saved");
  const used = t("Consommés", "Used");
  const calls = t("Appels MCP", "MCP calls");
  const formatDate = new Intl.DateTimeFormat(language, { day: "numeric", month: "short" });
  const compact = new Intl.NumberFormat(language, { notation: "compact", maximumFractionDigits: 1 });
  const short = (n: number) => n >= 1000000 ? compact.format(n) : number(n);
  const baseline = totals.savedTokens + totals.consumedTokens;
  const rows = [
    ["search", t("Chercher un skill", "Search skills"), metrics.searchCalls],
    ["read", t("Lire un fichier", "Read a file"), metrics.readCalls],
    ["execute", t("Exécuter du JavaScript", "Run JavaScript"), metrics.executeCalls],
    ["install", t("Installer un skill", "Install a skill"), metrics.installCalls],
    ["uninstall", t("Retirer un skill", "Remove a skill"), metrics.uninstallCalls],
  ] as const;
  const active = totals.calls > 0;
  return (
    <div className="savings-chart">
      <div className="row">
        <h3>{t("Économies par jour", "Daily savings")}</h3>
        <div className="segments">
          {[7, 30, 90].map((n) => (
            <button type="button" aria-pressed={range === n} key={n}
              onClick={() => { select(undefined); setRange(n); }}>
              {t("{n} j", "{n}d", { n })}
            </button>
          ))}
        </div>
      </div>
      {active ? <>
        <div className="activity-stats">
          <div><strong>≈ {usd(totals)}</strong>{t("Économie API", "API savings")}</div>
          <div><strong title={number(totals.savedTokens)}>{short(totals.savedTokens)}</strong>{t("Tokens économisés", "Tokens saved")}</div>
          <div><strong>{baseline ? percent(100 * totals.savedTokens / baseline) : "—"}</strong>{t("Taux d’économie", "Savings rate")}</div>
          <div><strong>{short(Math.round(totals.savedTokens / totals.calls))}</strong>{t("Gain par appel", "Saved per call")}</div>
        </div>
        <div className="chart-detail" aria-live="polite">
          <strong>{formatDate.format(current.date)}</strong>
          <span className="saved-key">{saved} <b>{number(current.savedTokens)}</b></span>
          <span className="used-key">{used} <b>{number(current.consumedTokens)}</b></span>
          <span>{calls} <b>{number(current.calls)}</b></span>
          <span className="daily-cost">≈ {usd(current)}</span>
        </div>
        <div className="chart-plot">
          <div className="chart-axis" aria-hidden="true">
            <span>{compact.format(scale)}</span><span>{compact.format(scale / 2)}</span><span>0</span>
          </div>
          <div className="chart-bars">
            {days.map((day, i) => (
              <button type="button" key={day.key} tabIndex={i === index ? 0 : -1}
                aria-label={[formatDate.format(day.date), saved, number(day.savedTokens), used,
                  number(day.consumedTokens), calls, number(day.calls), usd(day)].join(" ")}
                aria-pressed={i === index} onClick={() => select(i)}
                onPointerEnter={() => select(i)} onFocus={() => select(i)}
                onKeyDown={(e) => {
                  const move = { ArrowLeft: i - 1, ArrowRight: i + 1, Home: 0, End: range - 1 }[e.key];
                  if (move === undefined) return;
                  e.preventDefault();
                  const next = e.currentTarget.parentElement?.children[move];
                  if (next instanceof HTMLElement) next.focus();
                }}>
                <i className="saved-bar" style={{ height: 100 * day.savedTokens / scale + "%" }} />
                <i className="used-bar" style={{ height: 100 * day.consumedTokens / scale + "%" }} />
              </button>
            ))}
          </div>
          <div className="chart-dates" aria-hidden="true">
            {[0, Math.floor(range / 2), range - 1].map((i) => <span key={i}>{formatDate.format(days[i].date)}</span>)}
          </div>
        </div>
      </> : <p className="chart-empty">{metrics.daily && Object.keys(metrics.daily).length
        ? t("Aucun appel MCP sur cette période.", "No MCP calls during this period.")
        : t("Le graphique se remplira dès le prochain appel MCP. Les anciens totaux sont conservés.", "The chart starts with the next MCP call. Earlier totals are preserved.")}</p>}
      <div className="row chart-heading">
        <h3>{t("Outils MCP", "MCP tools")}</h3>
        <small>{active ? calls + " · " + number(totals.calls) : t("Depuis la remise à zéro", "Since reset")}</small>
      </div>
      {active && <div className="tool-breakdown tool-labels">
        <span /><span>{saved}</span><span>{used}</span><span>{t("Appels", "Calls")}</span>
      </div>}
      {rows.map(([name, description, total]) => {
        if (!active) return <div key={name} className="tool-count">
          <code>{name}</code><span>{description}</span><code>{number(total)}</code>
        </div>;
        const stats = tools.get(name) ?? empty();
        return <div key={name} className="tool-breakdown" title={description}>
          <div><code>{name}</code><span className="tool-track"><i style={{
            width: (totals.savedTokens ? 100 * stats.savedTokens / totals.savedTokens : 0) + "%",
          }} /></span></div>
          <span title={number(stats.savedTokens)}>{short(stats.savedTokens)}</span>
          <span title={number(stats.consumedTokens)}>{short(stats.consumedTokens)}</span>
          <span>{number(stats.calls)}</span>
        </div>;
      })}
    </div>
  );
}
