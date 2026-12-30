import { useState } from "react";
import DailyTrend from "./DailyTrend";
import { dollars, compareApiCosts, pricing } from "../lib/pricing";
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
  for (const [model, amount] of Object.entries(item.consumedByModel ?? {})) {
    totals.consumedByModel ??= {};
    totals.consumedByModel[model] = (totals.consumedByModel[model] ?? 0) + amount;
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
  const fallback = pricing(useWorkspace().settings);
  const [dimension, setDimension] = useState<"model" | "day" | "tool">("model");
  const { days, tools, totals } = series(metrics, range);
  const active = totals.calls > 0;
  // Totals from older versions have no dates. Never assign them to "today".
  const historic = !active && !Object.keys(metrics.daily ?? {}).length && metrics.totalCalls > 0;
  const summary = historic ? { ...metrics, calls: metrics.totalCalls } : totals;
  const cost = compareApiCosts(summary, fallback);
  const usd = (n: number) => dollars(n, language);
  const saved = t("Économisés", "Saved");
  const used = t("Consommés", "Used");
  const calls = t("Appels MCP", "MCP calls");
  const without = t("Sans Skeel", "Without Skeel");
  const withLabel = t("Avec Skeel", "With Skeel");
  const sinceReset = t("Depuis la remise à zéro", "Since reset");
  const savedLabel = t("Tokens économisés", "Tokens saved");
  const formatDate = new Intl.DateTimeFormat(language, { day: "numeric", month: "short" });
  const compact = new Intl.NumberFormat(language, { notation: "compact", maximumFractionDigits: 2 });
  const short = (n: number) => n >= 100000 ? compact.format(n) : number(n);
  const baseline = summary.savedTokens + summary.consumedTokens;
  const rate = baseline ? percent(100 * summary.savedTokens / baseline) : "—";
  const points = days.map((d) => ({ ...d, price: compareApiCosts(d, fallback) }));
  const breakdown = dimension === "day" && active
    ? points.filter((d) => d.calls).reverse().map((d) => ({
        name: formatDate.format(d.date), tokens: d.savedTokens, consumed: d.consumedTokens, ...d.price,
      }))
    : cost.rows.sort((a, b) => b.tokens - a.tokens).map((m) => ({
        ...m, name: m.reference ? t("Modèle de référence", "Reference model") + " · " +
          (m.name || t("Tarif personnalisé", "Custom price")) : m.name,
      }));
  const dimensions = [
    ["model", t("Modèle", "Model")],
    ["day", t("Jour", "Day")],
    ["tool", t("Outils MCP", "MCP tools")],
  ] as const;
  const rows = [
    ["search", t("Chercher un skill", "Search skills"), metrics.searchCalls],
    ["resolve", t("Résoudre une demande", "Resolve skills"), metrics.resolveCalls ?? 0],
    ["read", t("Lire un fichier", "Read a file"), metrics.readCalls],
    ["execute", t("Exécuter du JavaScript", "Run JavaScript"), metrics.executeCalls],
    ["install", t("Installer un skill", "Install a skill"), metrics.installCalls],
    ["uninstall", t("Retirer un skill", "Remove a skill"), metrics.uninstallCalls],
  ] as const;
  return (
    <div className="savings-chart">
      <div className="row chart-heading">
        <h3>{historic ? sinceReset : t("Économies par jour", "Daily savings")}</h3>
        <small>{calls} · {number(summary.calls)}</small>
        <div className="segments">
          {[7, 30, 90].map((n) => (
            <button type="button" aria-pressed={range === n} key={n} onClick={() => setRange(n)}>
              {t("{n} j", "{n}d", { n })}
            </button>
          ))}
        </div>
      </div>
      {(active || historic) && <>
        <div className="trend-overview">
          <div className="trend-summary">
            <strong title={number(summary.savedTokens)}>{short(summary.savedTokens)}</strong>
            <small>{savedLabel} · {rate}</small>
            <div className="compare-cost">
              <div><i className="without-key" />{without}<b>{usd(cost.withoutSkeel)}</b></div>
              <small>{number(baseline)} tokens</small>
              <div><i className="with-key" />{withLabel}<b>{usd(cost.withSkeel)}</b></div>
              <small>{number(summary.consumedTokens)} tokens</small>
            </div>
            <div className="trend-saving">
              <span>{t("Économie API estimée", "Estimated API savings")}</span>
              <strong>≈ {usd(cost.amount)}</strong>
            </div>
          </div>
          {active && <DailyTrend key={range} days={points} />}
          {historic && <p className="chart-empty">{t("Le graphique se remplira dès le prochain appel MCP. Les anciens totaux sont conservés.", "The chart starts with the next MCP call. Earlier totals are preserved.")}</p>}
        </div>
        <div className="activity-stats">
          <div>{t("Économie API", "API savings")}<strong>{usd(cost.amount)}</strong></div>
          <div>{without}<strong title={number(baseline)}>{short(baseline)}</strong></div>
          <div>{withLabel}<strong title={number(summary.consumedTokens)}>{short(summary.consumedTokens)}</strong></div>
          <div>{savedLabel}<strong>{short(summary.savedTokens)}</strong></div>
          <div>{t("Gain par appel", "Saved per call")}<strong>{short(Math.round(summary.savedTokens / summary.calls))}</strong></div>
        </div>
        <div className="token-split" aria-hidden="true">
          <i style={{width: (baseline ? 100 * summary.consumedTokens / baseline : 0) + "%"}} />
        </div>
        <div className="chart-detail">
          <span><i className="with-key" />{used} <b>{number(summary.consumedTokens)}</b></span>
          <span><i className="without-key" />{saved} <b>{number(summary.savedTokens)}</b></span>
          <span>{t("Taux d’économie", "Savings rate")} <b>{rate}</b></span>
        </div>
        <div className="row breakdown-title">
          <h3>{t("Répartition", "Breakdown")}</h3>
          {active && <div className="segments">
            {dimensions.map(([key, label]) => <button key={key} type="button" aria-pressed={dimension === key}
              onClick={() => setDimension(key)}>{label}</button>)}
          </div>}
        </div>
        {(dimension !== "tool" || historic) && <table className="usage-breakdown">
          <thead><tr>
            <th>{dimensions[dimension === "day" && active ? 1 : 0][1]}</th>
            <th>{without}</th><th>{withLabel}</th><th>{t("Économie API", "API savings")}</th>
            <th>{savedLabel}</th>
          </tr></thead>
          <tbody>{breakdown.map((row, i) => <tr key={row.name}>
            <td><span>{i + 1}</span>{row.name}
              {"usd" in row && <small>{usd(row.usd)} / 1M</small>}
              <i style={{width: (baseline ? (row.tokens + row.consumed) * 100 / baseline : 0) + "%"}} />
            </td>
            <td>{usd(row.withoutSkeel)}</td><td>{usd(row.withSkeel)}</td><td>{usd(row.amount)}</td>
            <td title={number(row.tokens)}>{short(row.tokens)}</td>
          </tr>)}</tbody>
        </table>}
      </>}
      {!active && !historic && <p className="chart-empty">{metrics.daily && Object.keys(metrics.daily).length
        ? t("Aucun appel MCP sur cette période.", "No MCP calls during this period.")
        : t("Le graphique se remplira dès le prochain appel MCP. Les anciens totaux sont conservés.", "The chart starts with the next MCP call. Earlier totals are preserved.")}</p>}
      {(!active || dimension === "tool") && <>
      {!active && <h3>{t("Outils MCP", "MCP tools")} · {sinceReset}</h3>}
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
      </>}
    </div>
  );
}
