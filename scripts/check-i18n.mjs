import fs from "node:fs";
import path from "node:path";
import ts from "typescript";

const strings = new Set();
const dynamic = new Set();
const locales = ["de", "zh-Hans", "zh-Hant", "ja", "ko"];
function extract(file) {
  const source = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true);
  function visit(node) {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === "t") {
      const arg = node.arguments[1];
      if (arg && ts.isStringLiteralLike(arg)) strings.add(arg.text);
      else if (!(file.endsWith("CatalogView.tsx") && arg?.getText(source) === "s.en"))
        dynamic.add(path.basename(file) + ": " + node.getText(source));
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
}
for (const file of fs.readdirSync("src", { recursive: true })) {
  if (/\.tsx?$/.test(file) && !file.endsWith("i18n.ts")) extract(path.join("src", file));
}
for (const skill of JSON.parse(fs.readFileSync("src/catalog.json", "utf8"))) strings.add(skill.en);
if (process.argv.includes("--list")) {
  console.log(JSON.stringify({ strings: [...strings], dynamic: [...dynamic] }));
} else {
  let errors = 0;
  if (dynamic.size) {
    console.error([...dynamic]);
    errors += dynamic.size;
  }
  for (const locale of locales) {
    const data = JSON.parse(fs.readFileSync("src/locales/" + locale + ".json", "utf8"));
    for (const key of strings) {
      if (!data[key]?.trim()) {
        console.error(locale, "Missing", key);
        errors++;
        continue;
      }
      const slots = (s) => (s.match(/\{[a-zA-Z0-9_]+\}/g) ?? []).sort().join();
      if (slots(key) !== slots(data[key])) {
        console.error(locale, "Incorrect placeholders", key);
        errors++;
      }
    }
    console.log(locale, strings.size, "messages checked");
  }
  if (errors > 0) process.exitCode = 1;
}
