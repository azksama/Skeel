import { type ReactNode } from "react";
import { Terminal } from "lucide-react";
import { CopyButton } from "./ui";

// Conserver les balises, les liens et les images du fichier en texte inerte.
import { useI18n } from "../lib/i18n";

function inline(text: string) {
  return text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/g).map((part, i) => {
    if (i % 2 === 0) return part;
    if (part.startsWith("`")) return <code key={i}>{part.slice(1, -1)}</code>;
    return <strong key={i}>{part.slice(2, -2)}</strong>;
  });
}

export default function Markdown({ source, fallbackTitle }: { source: string; fallbackTitle: string }) {
  const { t }=useI18n();
  const lines = source.replace(/^\uFEFF/, "").split(/\r?\n/);
  const blocks: ReactNode[] = [];
  if (lines[0] === "---") {
    const end = lines.indexOf("---", 1);
    if (end > 0) {
      const meta = lines.splice(0, end + 1);
      blocks.push(<details key="meta"><summary>{t("Métadonnées","Front matter")}</summary><pre>{meta.join("\n")}</pre></details>);
    }
  }
  if (!lines.find((l) => l.trim())?.startsWith("# ")) blocks.unshift(<h1 key="title">{fallbackTitle}</h1>);
  for (let i = 0; i < lines.length;) {
    const key = i;
    const line = lines[i++];
    if (!line.trim()) continue;
    const fence = line.match(/^\s*(`{3,}|~{3,})/);
    const heading = line.match(/^(#{1,6})\s+(.+)/);
    const list = line.match(/^\s*(\d+[.)]|[*+-])\s+/);
    if (fence) {
      const start = i;
      while (i < lines.length && !lines[i].trimStart().startsWith(fence[1])) i++;
      const code = lines.slice(start, i++).join("\n");
      blocks.push(
        <div className="code-block" key={key}>
          {!code.includes("\n") && <Terminal size={16} />}<pre>{code}</pre><CopyButton value={code} iconOnly />
        </div>,
      );
    } else if (heading) {
      const Tag = heading[1].length === 1 ? "h1" : heading[1].length === 2 ? "h3" : "h4";
      blocks.push(<Tag key={key}>{inline(heading[2])}</Tag>);
    } else if (list) {
      const numbered = /^\d/.test(list[1]);
      const Tag = numbered ? "ol" : "ul";
      const pattern = numbered ? /^\s*\d+[.)]\s+/ : /^\s*[*+-]\s+/;
      while (i < lines.length && pattern.test(lines[i])) i++;
      blocks.push(<Tag key={key} start={numbered ? parseInt(list[1], 10) : undefined}>
        {lines.slice(key, i).map((item, index) => <li key={index}>{inline(item.replace(pattern, ""))}</li>)}
      </Tag>);
    } else if (/^(-{3,}|\*{3,})$/.test(line)) {
      blocks.push(<hr key={key} />);
    } else {
      while (i < lines.length && lines[i].trim() && !/^(?:#|\s*(?:```|~~~|[*+-]\s|\d+[.)]\s))/.test(lines[i])) i++;
      blocks.push(<p key={key}>{inline(lines.slice(key, i).join("\n"))}</p>);
    }
  }
  return <article className="markdown">{blocks}</article>;
}
