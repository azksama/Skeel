import { useState } from "react";
import { RotateCcw, SlidersHorizontal } from "lucide-react";
import { errorMessage } from "../lib/format";
import { useI18n, type Language } from "../lib/i18n";
import { displayPath, useWorkspace } from "../lib/workspace";
import { Autostart, Choices, Connections, CopyLine, Modal, Transport } from "./ui";

export default function SettingsModal({ onClose, onReplay }: { onClose: () => void; onReplay: () => void }) {
  const { t, language } = useI18n();
  const { settings, status, save, navigate, notify } = useWorkspace();
  const [port, setPort] = useState(String(settings.port));
  const [transport, setTransport] = useState(settings.preferredTransport);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const title = t("Réglages", "Settings");
  const label = t("Langue de l’application", "App language");

  async function persist(nextLanguage?: Language) {
    setBusy(true);
    setError("");
    try {
      if (nextLanguage) {
        await save({ language: nextLanguage });
      } else {
        await save({ port: Number(port), preferredTransport: transport });
        notify(t("Réglages enregistrés.", "Settings saved."));
        onClose();
      }
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title={title} onClose={onClose} busy={busy} className="settings-modal">
      <div className="split">
        <aside className="rail preferences">
          <h1>{title}</h1>
          <section>
            <h4>{label}</h4>
            <Choices<Language> label={label} options={[["fr", "Français"], ["en", "English"]]}
              value={language} onChange={(lang) => void persist(lang)} disabled={busy} />
          </section>
          <Autostart />
          <section>
            <h4>{t("Dossier des skills", "Skills folder")}</h4>
            <CopyLine value={status.storePath} content={displayPath(status.storePath)}
              label={t("Copier le chemin du dossier", "Copy folder path")} />
          </section>
          <div className="preferences-replay">
            <button type="button" className="btn" disabled={busy} onClick={onReplay}>
              <RotateCcw size={16} />{t("Revoir la configuration initiale", "Run initial setup again")}
            </button>
          </div>
        </aside>
        <section className="reading settings-main">
          <header className="row">
            <h2>{t("Serveur MCP", "MCP server")}</h2>
            <code className="server-address"><span className={status.running ? "dot active" : "dot"} />
              {status.httpUrl.replace(/^https?:\/\//, "").split("/")[0]}
            </code>
          </header>
          <Connections />
          <form onSubmit={(event) => { event.preventDefault(); void persist(); }}>
            <div className="row">
              <label className="field">{t("Port HTTP", "HTTP port")}
                <input type="number" min={1024} max={65535} required value={port}
                  onChange={(e) => setPort(e.target.value)} />
              </label>
              <div className="field">{t("Transport préféré", "Preferred transport")}
                <Transport compact value={transport} onChange={setTransport} />
              </div>
            </div>
            {error && <p role="alert">{error}</p>}
            <div className="row">
              <button type="button" className="btn" onClick={() => navigate("editors")} disabled={busy}>
                <SlidersHorizontal size={16} />{t("Gérer les éditeurs", "Manage editors")}
              </button>
              <button type="submit" className="btn primary" disabled={busy}>{t("Enregistrer", "Save")}</button>
            </div>
          </form>
        </section>
      </div>
    </Modal>
  );
}
