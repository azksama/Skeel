import rates from "../api-pricing.json";
import type { AppSettings, ToolTotals } from "../types";

// Standard, uncached text input in USD per million tokens, short context.
// Snapshot and provider references are documented in the activity section of README.
export const models = rates;
export const reference = models[0];
export const validRate = (rate: number) => Number.isFinite(rate) && rate >= 0 && rate <= 1_000_000;
export function pricing(settings: AppSettings) {
  const rate = settings.apiInputPrice;
  if (settings.apiPriceModel === "custom" && rate != null && validRate(rate)) {
    return { id: "custom", name: "", usd: rate };
  }
  return models.find((m) => m.id === settings.apiPriceModel) ?? reference;
}

export function compareApiCosts(
  totals: Pick<ToolTotals, "savedTokens" | "savedByModel" | "consumedTokens" | "consumedByModel">,
  fallback: ReturnType<typeof pricing>,
) {
  // Attribute both sides of the comparison at the same rate. Unknown calls stay
  // separate even when their reference price matches an identified model.
  let saved = totals.savedTokens;
  let used = totals.consumedTokens;
  type ModelRow = typeof fallback & { tokens: number; consumed: number; reference: boolean;
    amount: number; withSkeel: number; withoutSkeel: number };
  const rows: ModelRow[] = [];
  let savedCost = 0;
  let usedCost = 0;
  function add(model: typeof fallback, tokens: number, consumed: number, reference: boolean) {
    if (!tokens && !consumed) return;
    saved -= tokens;
    used -= consumed;
    savedCost += model.usd * tokens;
    usedCost += model.usd * consumed;
    rows.push({ ...model, tokens, consumed, reference, amount: model.usd * tokens / 1e6,
      withSkeel: model.usd * consumed / 1e6, withoutSkeel: model.usd * (tokens + consumed) / 1e6 });
  }
  for (const model of models) {
    add(model, Math.min(saved, totals.savedByModel?.[model.id] ?? 0),
      Math.min(used, totals.consumedByModel?.[model.id] ?? 0), false);
  }
  add(fallback, saved, used, true);
  return { rows, amount: savedCost / 1e6, withSkeel: usedCost / 1e6, withoutSkeel: (savedCost + usedCost) / 1e6 };
}

export function estimateApiCost(
  totals: Pick<ToolTotals, "savedTokens" | "savedByModel">,
  fallback: ReturnType<typeof pricing>,
) {
  const { rows, amount } = compareApiCosts({ ...totals, consumedTokens: 0 }, fallback);
  return { reported: rows.filter((m) => !m.reference), remaining: rows.find((m) => m.reference)?.tokens ?? 0, amount };
}

export function dollars(value: number, language: string) {
  const digit = value > 0 && value < 0.01 ? 6 : 2;
  const formatter = new Intl.NumberFormat(language, {
    style: "currency", currency: "USD", currencyDisplay: "narrowSymbol",
    minimumFractionDigits: 2, maximumFractionDigits: digit,
  });
  return value > 0 && value < 0.000001 ? "< " + formatter.format(0.000001) : formatter.format(value);
}
