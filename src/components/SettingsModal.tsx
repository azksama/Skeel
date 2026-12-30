import { useEffect, useState } from "react";
import { RotateCcw, SlidersHorizontal, X } from "lucide-react";
import { errorMessage } from "../lib/format";
import { useI18n, type Language } from "../lib/i18n";
import { displayPath, useWorkspace } from "../lib/workspace";
import { Autostart, Choices, Connections, CopyLine, Switch, Transport } from "./ui";
import { MaintenanceSettings } from "./Maintenance";
import LanguagePicker from "./LanguagePicker";
import Integrations from "./Integrations";
import ProjectProfiles from "./ProjectProfiles";
type Panel = "server" | "updates" | "integrations";

export default function SettingsModal({ initial, onClose, onReplay }: { initial: Panel; onClose: () => void; onReplay: () => void }) {
  const { t } = useI18n();
  const { settings, status, save, navigate, notify } = useWorkspace();
  const [port, setPort] = useState(String(settings.port));
  const [httpReadOnly, setHttpReadOnly] = useState(settings.httpReadOnly ?? false);
  const [transport, setTransport] = useState(settings.preferredTransport);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const title = t("Réglages", "Settings");
  const [panel, setPanel] = useState<Panel>(initial);
  useEffect(()=>{
    const key=(e:KeyboardEvent)=>{
      if(e.key==="Escape" && !busy && !document.querySelector("dialog[open]")) onClose();
    };
    window.addEventListener("keydown",key);
    return ()=>window.removeEventListener("keydown",key);
  },[busy,onClose]);

  async function persist(nextLanguage?: Language) {
    setBusy(true);
    setError("");
    try {
      if (nextLanguage) {
        await save({ language: nextLanguage });
      } else {
        await save({ port: Number(port), preferredTransport: transport, httpReadOnly });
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
    <section aria-label={title} className="settings-modal">
      <button className="icon-btn dialog-close" onClick={onClose} disabled={busy} aria-label={t("Fermer les réglages","Close settings")}><X size={18}/></button>
      <div className="split">
        <aside className="rail preferences">
          <h1>{title}</h1>
          <Choices<Panel> label={title} options={[
            ["server", t("Serveur MCP","MCP server")],
            ["updates", t("Mises à jour","Updates")],
            ["integrations", t("Intégrations","Integrations")],
          ]}
            value={panel} onChange={setPanel}/>
          <LanguagePicker compact onChange={lang => void persist(lang)} disabled={busy} />
          {error && <p role="alert">{error}</p>}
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
        {panel==="integrations" ? <Integrations/> : panel==="updates" ? <MaintenanceSettings/> : <section className="reading settings-main">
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
            <Switch label={t("HTTP en lecture seule", "Read-only HTTP")} checked={httpReadOnly}
              description={t("Autoriser uniquement la recherche et la lecture. Bloquer les scripts, les installations et les suppressions.", "Allow search and read only. Block scripts, installs and removals.")}
              onChange={setHttpReadOnly} disabled={busy} />
            <div className="row">
              <button type="button" className="btn" onClick={() => navigate("editors")} disabled={busy}>
                <SlidersHorizontal size={16} />{t("Gérer les éditeurs", "Manage editors")}
              </button>
              <button type="submit" className="btn primary" disabled={busy}>{t("Enregistrer", "Save")}</button>
            </div>
          </form>
          <ProjectProfiles />
        </section>}
      </div>
    </section>
  );
}
