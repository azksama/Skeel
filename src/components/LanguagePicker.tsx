import { useEffect, useId, useRef } from "react";
import { ChevronDown } from "lucide-react";
import { useI18n, type Language } from "../lib/i18n";

const names: Record<Language, string> = {
  fr: "Français",
  en: "English",
  de: "Deutsch",
  "zh-Hans": "简体中文",
  "zh-Hant": "繁體中文",
  ja: "日本語",
  ko: "한국어",
};

function Label({ code }: { code: Language }) {
  return (
    <>
      <img src={"/flags/" + code + ".svg"} alt="" width={21} height={14} />
      <span lang={code}>{names[code]}</span>
    </>
  );
}

export default function LanguagePicker({
  disabled,
  onChange,
  compact = false,
}: {
  disabled: boolean;
  onChange: (language: Language) => void;
  compact?: boolean;
}) {
  const { t, language } = useI18n();
  const id = useId();
  const disclosure = useRef<HTMLDetailsElement>(null);
  const title = t("Langue de l’application", "App language");
  useEffect(() => {
    if (!compact) return;
    const outside = (e: Event) => {
      const current = disclosure.current;
      if (current?.open && !current.contains(e.target as Node)) current.open = false;
    };
    document.addEventListener("pointerdown", outside);
    document.addEventListener("focusin", outside);
    return () => {
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("focusin", outside);
    };
  }, [compact]);
  const collapse = () => {
    if (!disclosure.current) return;
    disclosure.current.open = false;
    disclosure.current.querySelector("summary")?.focus();
  };
  const options = (
    <fieldset className="language-cards" disabled={disabled}>
      <legend className={compact ? "sr-only" : undefined}>{title}</legend>
      <div className="language-options">
        {(Object.keys(names) as Language[]).map((code) => (
          <label key={code}>
            <Label code={code} />
            <input
              type="radio"
              name={id}
              value={code}
              checked={code === language}
              onChange={() => onChange(code)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && compact) {
                  event.preventDefault();
                  collapse();
                }
              }}
              onClick={() => collapse()}
            />
          </label>
        ))}
      </div>
    </fieldset>
  );
  if (!compact) return options;
  return (
    <section>
      <h4>{title}</h4>
      <details
        className="language-menu"
        ref={disclosure}
        onKeyDown={(event) => {
          if (event.key === "Escape" && disclosure.current?.open) {
            event.stopPropagation();
            collapse();
          }
        }}
      >
        <summary aria-label={title + " · " + names[language]}>
          <Label code={language} />
          <ChevronDown size={16} />
        </summary>
        {options}
      </details>
    </section>
  );
}
