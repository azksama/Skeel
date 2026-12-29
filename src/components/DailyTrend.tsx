import { useState } from "react";
import { useI18n } from "../lib/i18n";
import { dollars } from "../lib/pricing";

type Day = { key: string; date: Date; savedTokens: number; consumedTokens: number;
  price: { withoutSkeel: number; withSkeel: number; amount: number } };

// Smooth each segment within its endpoints so empty days stay on the baseline.
// Use the same interpolation for both lines so they cannot cross.
function line(values: number[], max: number) {
  const dx = 1000 / (values.length - 1);
  const y = (v: number) => 200 * (1 - v / max);
  return values.reduce((path, v, i) => {
    if (!i) return "M0 " + y(v);
    return path + " C" + ((i - .60) * dx) + " " + y(values[i - 1]) +
      " " + ((i - .40) * dx) + " " + y(v) + " " + i * dx + " " + y(v);
  }, "");
}

function ceiling(value: number) {
  if (!value) return 1;
  const unit = 10 ** Math.floor(Math.log10(value));
  return Math.ceil(value / unit * 2) * unit / 2;
}

export default function DailyTrend({ days }: { days: Day[] }) {
  const { t, language, number } = useI18n();
  const [selected, select] = useState<number>();
  const [cost, setCost] = useState(false);
  const end = days.length - 1;
  const index = selected ?? days.reduce((last, d, i) => d.savedTokens + d.consumedTokens ? i : last, end);
  const date = new Intl.DateTimeFormat(language, { day: "numeric", month: "short" });
  const compact = new Intl.NumberFormat(language, { notation: "compact", maximumSignificantDigits: 3 });
  const without = t("Sans Skeel", "Without Skeel");
  const withLabel = t("Avec Skeel", "With Skeel");
  const before = days.map((d) => cost ? d.price.withoutSkeel : d.savedTokens + d.consumedTokens);
  const after = days.map((d) => cost ? d.price.withSkeel : d.consumedTokens);
  const max = ceiling(Math.max(...before));
  const formatted = (value: number) => cost ? dollars(value, language) : number(value);
  const aria = (i: number) => [date.format(days[i].date), without, formatted(before[i]), withLabel, formatted(after[i])].join(" ");
  const x = index / end * 100 + "%";
  return <section className="daily-trend">
    <div className="row">
      <h3>{cost ? t("Coût API par jour", "Daily API cost") : t("Tokens par jour", "Daily tokens")}</h3>
      <div className="segments">
        <button type="button" aria-pressed={!cost} onClick={() => setCost(false)}>Tokens</button>
        <button type="button" aria-pressed={cost} onClick={() => setCost(true)}>USD</button>
      </div>
    </div>
    <div className="chart-plot">
      <div className="chart-axis" aria-hidden="true">
        {[4,3,2,1,0].map((n) => <span key={n}>{compact.format(max * n / 4)}</span>)}
      </div>
      <div className="trend-lines">
        <svg viewBox="0 0 1000 200" preserveAspectRatio="none" aria-hidden="true">
          {[before, after].map((values, i) => {
            const path = line(values, max);
            return <g key={i} className={i ? "with-key" : "without-key"}>
              <path d={path + " L1000 200 H0 Z"} fill="currentColor" fillOpacity={i ? ".18" : ".10"} />
              <path d={path} fill="none" stroke="currentColor" strokeWidth="2" vectorEffect="non-scaling-stroke" />
            </g>;
          })}
        </svg>
        <span className="day-cursor" style={{ left: x }} aria-hidden="true">
          <i className="without-key" style={{ bottom: 100 * before[index] / max + "%" }} />
          <i className="with-key" style={{ bottom: 100 * after[index] / max + "%" }} />
        </span>
        <div className="chart-bars">
          {days.map((day, i) => <button type="button" key={day.key} tabIndex={i === index ? 0 : -1}
            aria-label={aria(i)} aria-pressed={i === index} onClick={() => select(i)}
            onPointerEnter={() => select(i)} onFocus={() => select(i)}
            onKeyDown={(e) => {
              const move = { ArrowLeft: i - 1, ArrowRight: i + 1, Home: 0, End: end }[e.key];
              if (move === undefined) return;
              e.preventDefault();
              const next = e.currentTarget.parentElement?.children[move];
              if (next instanceof HTMLElement) next.focus();
            }} />)}
        </div>
      </div>
      <div className="chart-dates" aria-hidden="true">
        {[0, Math.floor(end / 2), end].map((i) => <span key={i}>{date.format(days[i].date)}</span>)}
      </div>
    </div>
    <div className="chart-detail" aria-live="polite">
      <span>{date.format(days[index].date)}</span>
      <span><i className="without-key" />{without} <b>{formatted(before[index])}</b></span>
      <span><i className="with-key" />{withLabel} <b>{formatted(after[index])}</b></span>
    </div>
  </section>;
}
