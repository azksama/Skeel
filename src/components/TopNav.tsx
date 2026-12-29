import { Settings } from "lucide-react";
import { useI18n } from "../lib/i18n";
import { useWorkspace, type View } from "../lib/workspace";
import { Brand } from "./SkeelLogo";

export default function TopNav({ current }: { current: View }) {
  const { t } = useI18n();
  const { navigate, showSettings } = useWorkspace();
  const selected =
    current === "updates" || current === "copies"
      ? "skills"
      : current === "catalog" || current === "import" || current === "activity"
        ? "home"
        : current;
  const links = [
    ["home", t("Accueil", "Home")],
    ["skills", t("Mes skills", "My skills")],
    ["editors", t("Éditeurs", "Editors")],
    ["playground", t("Playground", "Playground")],
  ] as const;
  const settings = t("Réglages", "Settings");
  return (
    <header className="topnav" data-tauri-drag-region>
      <button
        type="button"
        className="brand-link"
        aria-label={t("Accueil Skeel", "Skeel home")}
        onClick={() => navigate("home")}
      >
        <Brand size={27} />
      </button>
      <nav aria-label={t("Navigation principale", "Main navigation")}>
        {links.map(([id, title]) => (
          <button
            key={id}
            type="button"
            aria-current={selected === id ? "page" : undefined}
            onClick={() => navigate(id)}
          >
            {title}
          </button>
        ))}
      </nav>
      <button
        type="button"
        className="icon-btn preferences-link"
        onClick={showSettings}
        aria-label={settings}
        title={settings}
        aria-haspopup="dialog"
      >
        <Settings size={18} />
      </button>
    </header>
  );
}
