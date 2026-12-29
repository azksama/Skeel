import { createContext, useContext } from "react";
import type { AppSettings } from "../types";

export type Language = AppSettings["language"];
export const LanguageContext = createContext<Language>("fr");

export function useI18n() {
  const language = useContext(LanguageContext);
  const locale = language === "fr" ? "fr-FR" : "en-US";
  const t = (fr: string, en: string) => language === "fr" ? fr : en;
  const number = (value: number, precision = 0) => value.toLocaleString(locale, {
    minimumFractionDigits: precision,
    maximumFractionDigits: precision,
  });
  const percent = (value: number) => number(value, 1) + t(" %", "%");
  const count = (n: number, fr: string, en = fr) => {
    const singular = language === "fr" ? n <= 1 : n === 1;
    return `${number(n)} ${t(fr, en)}${singular ? "" : "s"}`;
  };
  return { language, t, number, percent, count };
}
