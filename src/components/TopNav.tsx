import { Activity, BookOpen, Cable, ChevronDown, FolderInput, Settings, SquareTerminal } from "lucide-react";
import { useI18n } from "../lib/i18n";
import { useWorkspace, type View } from "../lib/workspace";
import { Brand } from "./SkeelLogo";

export default function TopNav({ current }: { current: View }) {
  const { t, number } = useI18n();
  const { status, harnesses, editors, navigate, showSettings } = useWorkspace();
  const discovered = new Set(harnesses.flatMap((h) => h.discoveredSkills.map((s) => s.sourcePath))).size;
  const connected = editors.filter((h) => h.mcpInstalled).length;
  const links = [
    { id: "skills", title: t("Mes skills", "My skills"), icon: BookOpen },
    { id: "import", title: t("Importer", "Import"), icon: FolderInput, count: discovered },
    { id: "editors", title: t("Éditeurs", "Editors"), icon: Cable, count: connected },
    { id: "playground", title: "Playground", icon: SquareTerminal },
    { id: "activity", title: t("Activité", "Activity"), icon: Activity },
  ] as const;
  const settings = t("Réglages", "Settings");
  return (
    <header className="topnav">
      <Brand />
      <nav aria-label={t("Navigation principale", "Main navigation")}>
        {links.map(({ id, title, icon: Icon, ...info }) => (
          <button key={id} type="button" aria-current={current === id ? "page" : undefined}
            onClick={() => navigate(id)}>
            <Icon size={16} aria-hidden="true" />{title}
            {"count" in info && <span className="nav-count">{number(info.count)}</span>}
          </button>
        ))}
      </nav>
      <div className="nav-actions">
        <button type="button" className="status-button" onClick={showSettings} aria-haspopup="dialog">
          <span className={status.running ? "dot active" : "dot"} />
          {status.running ? t("MCP actif", "MCP active") : t("MCP inactif", "MCP inactive")}
          <ChevronDown size={14} />
        </button>
        <button type="button" className="icon-btn" onClick={showSettings} aria-label={settings}
          title={settings} aria-haspopup="dialog"><Settings size={18} /></button>
      </div>
    </header>
  );
}
