import { createContext, useContext } from "react";
import type { AppSettings } from "../types";

export type Language = AppSettings["language"];
export const LanguageContext = createContext<Language>("fr");
type Dictionary = Record<string, string>;
type AdditionalLanguage = Exclude<Language, "fr" | "en">;
const loaders: Record<AdditionalLanguage, () => Promise<{ default: Dictionary }>> = {
  de: () => import("../locales/de.json"),
  "zh-Hans": () => import("../locales/zh-Hans.json"),
  "zh-Hant": () => import("../locales/zh-Hant.json"),
  ja: () => import("../locales/ja.json"),
  ko: () => import("../locales/ko.json"),
};
const catalogs: Partial<Record<AdditionalLanguage, Dictionary>> = {};
export async function prepareLanguage(language: Language): Promise<Language> {
  // Older or manually edited settings may not use a supported tag.
  if (language === "fr" || language === "en") return language;
  if (!Object.prototype.hasOwnProperty.call(loaders, language)) return "fr";
  if (!catalogs[language]) catalogs[language] = (await loaders[language]()).default;
  return language;
}

const localeIds: Record<Language, string> = {
  fr: "fr-FR",
  en: "en-US",
  de: "de-DE",
  "zh-Hans": "zh-CN",
  "zh-Hant": "zh-TW",
  ja: "ja-JP",
  ko: "ko-KR",
};

export function translator(language: Language) {
  return (fr: string, en: string, values?: Record<string, string | number>) => {
    const template = language === "fr" ? fr : language === "en" ? en : (catalogs[language]?.[en] ?? en);
    return values
      ? template.replace(/\{(\w+)\}/g, (original, key) => String(values[key] ?? original))
      : template;
  };
}

const units: Record<string, [string, string, string, string, string, string]> = {
  skill: ["Skill", "Skills", " 个技能", " 個技能", " 件のスキル", "개 스킬"],
  source: ["Quelle", "Quellen", " 个来源", " 個來源", " 件のソース", "개 소스"],
  editor: ["Editor", "Editoren", " 个编辑器", " 個編輯器", " 件のエディター", "개 편집기"],
  folder: ["Ordner", "Ordner", " 个文件夹", " 個資料夾", " 個のフォルダー", "개 폴더"],
  document: ["Dokument", "Dokumente", " 份文档", " 份文件", " 件のドキュメント", "개 문서"],
  result: ["Ergebnis", "Ergebnisse", " 条结果", " 筆結果", " 件の結果", "개 결과"],
  file: ["Datei", "Dateien", " 个文件", " 個檔案", " 件のファイル", "개 파일"],
  duplicate: ["Duplikat", "Duplikate", " 项重复", " 個重複項目", " 件の重複", "개 중복"],
};
export function useI18n() {
  const language = useContext(LanguageContext);
  const locale = localeIds[language] ?? "en-US";
  const t = translator(language);
  const number = (value: number, precision = 0) =>
    value.toLocaleString(locale, {
      minimumFractionDigits: precision,
      maximumFractionDigits: precision,
    });
  const percent = (value: number) =>
    (value / 100).toLocaleString(locale, {
      style: "percent",
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    });
  const count = (n: number, fr: string, en = fr) => {
    const words = units[en];
    if (language === "de" && words) return number(n) + " " + words[n === 1 ? 0 : 1];
    if (words && language !== "fr" && language !== "en" && language !== "de") {
      return number(n) + words[{ "zh-Hans": 2, "zh-Hant": 3, ja: 4, ko: 5 }[language]];
    }
    const singular = language === "fr" ? n <= 1 : n === 1;
    return number(n) + " " + (language === "fr" ? fr : en) + (singular ? "" : "s");
  };
  return { language, t, number, percent, count };
}
