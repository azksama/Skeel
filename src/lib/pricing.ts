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

export function estimateApiCost(
  totals: Pick<ToolTotals, "savedTokens" | "savedByModel">,
  fallback: ReturnType<typeof pricing>,
) {
  // Do not reprice identified calls when the user changes their reference model.
  let remaining = totals.savedTokens;
  const reported = [];
  let weighted = 0;
  for (const model of models) {
    const tokens = Math.min(remaining, totals.savedByModel?.[model.id] ?? 0);
    if (!tokens) continue;
    remaining -= tokens;
    weighted += model.usd * tokens;
    reported.push({ ...model, tokens });
  }
  return {
    reported,
    remaining,
    amount: (weighted + remaining * fallback.usd) / 1_000_000,
  };
}

export function dollars(value: number, language: string) {
  const digit = value > 0 && value < 0.01 ? 6 : 2;
  const formatter = new Intl.NumberFormat(language, {
    style: "currency", currency: "USD", currencyDisplay: "narrowSymbol",
    minimumFractionDigits: 2, maximumFractionDigits: digit,
  });
  return value > 0 && value < 0.000001 ? "< " + formatter.format(0.000001) : formatter.format(value);
}
