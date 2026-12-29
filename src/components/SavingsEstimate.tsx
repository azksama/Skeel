import { useEffect, useState } from "react";
import type { OnboardingSavingsEstimate } from "../types";
import { useI18n } from "../lib/i18n";

function Counter({ gain, percent }: { gain: number; percent: string }) {
  const { t, number } = useI18n();
  const [elapsed, setElapsed] = useState(() => matchMedia("(prefers-reduced-motion: reduce)").matches ? 1640 : 0);
  useEffect(() => {
    const media = matchMedia("(prefers-reduced-motion: reduce)");
    const start = performance.now();
    let frame = 0;
    function finish() {
      cancelAnimationFrame(frame);
      setElapsed(1640);
    }
    function tick(time: number) {
      const ms = time - start;
      if (ms >= 1640) return finish();
      setElapsed(ms);
      frame = requestAnimationFrame(tick);
    }
    if (media.matches) finish();
    else frame = requestAnimationFrame(tick);
    media.addEventListener("change", finish);
    return () => {
      media.removeEventListener("change", finish);
      cancelAnimationFrame(frame);
    };
  }, []);

  const p = Math.min(1, Math.max(0, (elapsed - 200) / 1400));
  const value = Math.round(gain * (1 - Math.pow(1 - p, 3) * (1 + 2.25 * p)));
  const reveal = Math.min(1, Math.max(0, (elapsed - 1280) / 360));
  const label = t("tokens économisés", "tokens saved");
  return (
    <>
      <div aria-hidden="true" className="estimate-counter">
        <strong className="big-counter" style={{ fontSize: number(gain).length > 8 ? "clamp(32px, 4vw, 56px)" : undefined }}>
          {number(value)}
        </strong>
        <h2>{label}</h2>
        <span className="estimate-percent" style={{ opacity: reveal, transform: `translateY(${(1 - reveal) * 5}px)` }}>
          −{percent}
        </span>
      </div>
      <span className="sr-only" aria-live="polite" aria-atomic="true">
        {elapsed >= 1600 ? `${number(gain)} ${label} (−${percent})` : ""}
      </span>
    </>
  );
}

export default function SavingsEstimate({ estimate }: { estimate: OnboardingSavingsEstimate }) {
  const { t, number, percent, count } = useI18n();
  const { skillsCount, fullLoadTokens, filteredTokens, savedTokens, savingsPercent, exampleSlug, exampleName } = estimate;
  const max = Math.max(fullLoadTokens, filteredTokens, 1);
  return (
    <div className="estimate">
      <p>{t("Estimation pour une requête", "Estimate for one request")}</p>
      {savedTokens > 0 ? <Counter gain={savedTokens} percent={percent(savingsPercent)} />
        : <h2 className="cost-only">{t("Coût comparé en tokens", "Token cost comparison")}</h2>}
      <div className="estimate-bars">
        <div className="row">
          <span>{count(skillsCount, "skill")} · SKILL.md</span><code>{number(fullLoadTokens)}</code>
        </div>
        <div className="track"><span style={{ width: `${100 * fullLoadTokens / max}%` }} /></div>
        <div className="row">
          <strong>{t("Un skill avec Skeel", "One skill with Skeel")}</strong><code>{number(filteredTokens)}</code>
        </div>
        <div className="track"><span style={{ width: `${100 * filteredTokens / max}%` }} /></div>
      </div>
      <p>{t("Exemple avec le skill", "Example using")} <code>{exampleSlug ?? exampleName}</code>{t(", recherche comprise.", ", including search.")}<br />
        {t("Estimation sur les fichiers SKILL.md importés. Le coût varie selon la requête.",
          "Estimated from imported SKILL.md files. Cost varies by request.")}</p>
    </div>
  );
}
