import { useState } from "react";
import { SlidersHorizontal } from "lucide-react";
import { dollars, estimateApiCost, models, pricing, validRate } from "../lib/pricing";
import { useI18n } from "../lib/i18n";
import { useWorkspace } from "../lib/workspace";
import { errorMessage } from "../lib/format";
import type { TokenMetrics } from "../types";
import { Modal } from "./ui";

export default function ApiSavings({ metrics }: { metrics: TokenMetrics }) {
  const { t, language, number } = useI18n();
  const { settings, save } = useWorkspace();
  const base = pricing(settings);
  const [dialog, open] = useState(false);
  const [model, setModel] = useState(base.id);
  const [custom, changePrice] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const price = Number(custom.trim().replace(",", "."));
  const valid = model !== "custom" || (/^\d+(?:[.,]\d+)?$/.test(custom.trim()) && validRate(price));
  const preview = pricing({ ...settings, apiPriceModel: model, apiInputPrice: valid ? price : null });
  const current = estimateApiCost(metrics, base);
  const result = dialog && valid ? estimateApiCost(metrics, preview) : current;
  const title = t("Économie API estimée", "Estimated API savings");
  const fallback = t("Modèle de référence", "Reference model");
  const manual = t("Tarif personnalisé", "Custom price");
  const known = result.reported.map((r) => r.name).join(", ");
  const label = result.remaining || !known
    ? [known, fallback + " · " + (base.name || manual)].filter(Boolean).join(" + ")
    : known;
  const unit = t("USD par million de tokens d’entrée", "USD per million input tokens");
  return <>
    <button className="api-savings" type="button" onClick={() => {
      setError("");
      setModel(base.id);
      changePrice(String(settings.apiInputPrice ?? base.usd));
      open(true);
    }}>
      <span className="row">{title}<SlidersHorizontal size={15} /></span>
      <strong>≈ {dollars(current.amount, language)}</strong>
      <small className="ellipsis" title={label}>{label}</small>
    </button>
    {dialog && <Modal title={title} onClose={() => open(false)} busy={busy} className="install-modal api-rate">
      <form onSubmit={async (event) => {
        event.preventDefault();
        if (!valid) return;
        setBusy(true);
        try {
          await save({ apiPriceModel: model, apiInputPrice: model === "custom" ? price : null });
          open(false);
        } catch (e) {
          setError(errorMessage(e));
        } finally {
          setBusy(false);
        }
      }}>
        <h2>{title}</h2>
        <p>{t("Les appels identifiés utilisent le tarif de leur modèle. Le modèle de référence s’applique aux autres appels et aux anciens totaux.",
          "Identified calls use their own model’s price. The reference model applies to other calls and earlier totals.")}</p>
        <label className="field">{fallback}
          <select value={model} disabled={busy} onChange={(e) => setModel(e.target.value)}>
            {models.map((m) => <option value={m.id} key={m.id}>{m.name} · {dollars(m.usd, language)}</option>)}
            <option value="custom">{manual}</option>
          </select>
        </label>
        {model === "custom" ? <label className="field">{unit}
          <input inputMode="decimal" required maxLength={14} value={custom} aria-invalid={!valid}
            disabled={busy} onChange={(e) => changePrice(e.target.value)} />
        </label> : <small>{unit}</small>}
        <div className="api-calculation">
          {result.reported.map((r) => <div key={r.id} className="row">
            <span>{r.name} · {number(r.tokens)}</span>
            <code>{dollars(r.tokens * r.usd / 1_000_000, language)}</code>
          </div>)}
          {!!result.remaining && <div className="row">
            <span>{fallback} · {number(result.remaining)}</span>
            <code>{valid ? dollars(result.remaining * preview.usd / 1_000_000, language) : "—"}</code>
          </div>}
          <div className="row"><strong>{t("Tokens économisés", "Tokens saved")} · {number(metrics.savedTokens)}</strong>
            <strong>{valid ? dollars(result.amount, language) : "—"}</strong>
          </div>
        </div>
        <small>{t("Tarifs standard du 29/12/2026, contexte court, hors cache et abonnement. Estimation indépendante de la facture.",
          "Standard rates as of Dec 29, 2026 for short contexts, excluding caching and subscriptions. Actual billing may differ.")}</small>
        {error && <p role="alert">{error}</p>}
        <footer className="row">
          <button type="button" className="text-button" disabled={busy} onClick={() => open(false)}>{t("Annuler", "Cancel")}</button>
          <button type="submit" className="btn primary" disabled={!valid || busy}>{t("Enregistrer", "Save")}</button>
        </footer>
      </form>
    </Modal>}
  </>;
}
