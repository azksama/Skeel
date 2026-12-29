import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriRuntime } from "../api/tauri";
import { translator, type Language } from "../lib/i18n";
import type { ServerStatus } from "../types";

export default function WindowBar({
  language = "fr",
  status,
  onSettings,
}: {
  language?: Language;
  status?: ServerStatus;
  onSettings?: () => void;
}) {
  const [maximized, setMaximized] = useState(false);
  const native = isTauriRuntime() && navigator.userAgent.includes("Windows");
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    if (!native) return;
    let active = true;
    const app = getCurrentWindow();
    const update = () => {
      void app
        .isMaximized()
        .then((value) => {
          if (active) setMaximized(value);
        })
        .catch(() => setFailed(true));
    };
    update();
    const off = app.onResized(update);
    return () => {
      active = false;
      void off.then((dispose) => dispose());
    };
  }, [native]);
  const [dismissed, setDismissed] = useState(false);
  useEffect(() => {
    const dismiss = (e: KeyboardEvent) => {
      if (e.key === "Escape") setDismissed(true);
    };
    window.addEventListener("keydown", dismiss);
    return () => window.removeEventListener("keydown", dismiss);
  }, []);
  const controls = native || !isTauriRuntime();
  if (!controls && !status) return null;
  const t = translator(language);
  const buttons = [
    { label: t("Réduire", "Minimize"), glyph: "M1 6.5h10", action: () => getCurrentWindow().minimize() },
    {
      label: maximized ? t("Restaurer", "Restore") : t("Agrandir", "Maximize"),
      glyph: maximized ? "M3.5 2.5v-2h8v8h-2M.5 3.5h8v8h-8z" : "M1.5 1.5h9v9h-9z",
      action: () => getCurrentWindow().toggleMaximize(),
    },
    { label: t("Fermer", "Close"), glyph: "M1 1l10 10M1 11L11 1", action: () => getCurrentWindow().close() },
  ];
  const label = status?.running ? t("MCP actif", "MCP active") : t("MCP inactif", "MCP offline");
  return (
    <div
      className={controls ? "window-titlebar" : "window-titlebar system"}
      role="group"
      aria-label={t("Fenêtre", "Window")}
    >
      {controls && <div className="window-drag" data-tauri-drag-region />}
      {status && (
        <button
          type="button"
          className="mcp-indicator"
          onClick={onSettings}
          aria-haspopup="dialog"
          aria-label={label}
          aria-describedby="server-tip"
          onFocus={() => setDismissed(false)}
          onMouseEnter={() => setDismissed(false)}
        >
          <span className={status.running ? "dot active" : "dot"} />
          <span role="tooltip" id="server-tip" hidden={dismissed}>
            <strong>{label}</strong>
            <code>{status.httpUrl.replace(/^https?:\/\//, "").split("/")[0]}</code>
          </span>
        </button>
      )}
      {failed && <span role="alert">{t("Commande indisponible", "Command unavailable")}</span>}
      {controls &&
        buttons.map(({ label, glyph, action }, i) => (
          <button
            key={i}
            type="button"
            aria-label={label}
            title={label}
            onClick={() => {
              if (native) void action().catch(() => setFailed(true));
              else if (i === 1) setMaximized((v) => !v);
            }}
          >
            <svg
              aria-hidden="true"
              width="12"
              height="12"
              viewBox="0 0 12 12"
              fill="none"
              stroke="currentColor"
            >
              <path d={glyph} />
            </svg>
          </button>
        ))}
    </div>
  );
}
