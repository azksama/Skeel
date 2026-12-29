import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Download, RefreshCw } from "lucide-react";
import { isTauriRuntime } from "../api/tauri";
import { errorMessage, formatBytes } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { appVersion } from "../lib/maintenance";
import { editorName, useWorkspace } from "../lib/workspace";
import type { UpdateStatus } from "../types";
import { Choices, CopyLine, Modal, Switch } from "./ui";

export function MaintenanceSettings() {
  const { t } = useI18n();
  const { settings, save, maintenance, editors, refresh, navigate } = useWorkspace();
  const { checkingApp, checkApp, appUpdate, appError, showOffer } = maintenance;
  const [handler, setHandler] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const connected = editors.filter((e) => e.mcpInstalled);
  const guides = connected.filter((e) => e.guideStatus === "installed");
  const missing = connected.filter((e) => e.guideStatus === "missing");
  const conflicts = connected.filter((e) => e.guideStatus === "conflict");
  const channelTitle = t("Canal de mise à jour", "Update channel");
  useEffect(() => {
    if (isTauriRuntime())
      void invoke<boolean>("browser_link_status")
        .then(setHandler)
        .catch(() => setHandler(false));
  }, []);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="reading settings-main maintenance">
      <header className="row">
        <h2>{t("Mises à jour et intégrations", "Updates and integrations")}</h2>
        <code>Skeel {appVersion}</code>
      </header>
      <section>
        <div className="row">
          <h4>{channelTitle}</h4>
          <Choices<"stable" | "beta">
            label={channelTitle}
            value={settings.updateChannel}
            onChange={(updateChannel) => void run(() => save({ updateChannel }))}
            disabled={busy || checkingApp}
            options={[
              ["stable", t("Stable", "Stable")],
              ["beta", t("Bêta", "Beta")],
            ]}
          />
        </div>
        <Switch
          label={t("Vérifier les mises à jour de Skeel", "Check for Skeel updates")}
          disabled={busy}
          checked={settings.checkAppUpdates}
          onChange={(checkAppUpdates) => void run(() => save({ checkAppUpdates }))}
          description={t(
            "Au démarrage, puis toutes les 6 heures. Skeel vous demande votre accord avant toute installation.",
            "At startup and every 6 hours. Skeel asks for your approval before installing.",
          )}
        />
        <div className="row check-action">
          <button className="btn" disabled={busy || checkingApp} onClick={() => void checkApp()}>
            <RefreshCw size={16} />
            {checkingApp ? t("Vérification…", "Checking…") : t("Vérifier maintenant", "Check now")}
          </button>
          {!checkingApp &&
            !appError &&
            appUpdate &&
            (appUpdate.latest ? (
              <button className="text-button" onClick={() => showOffer(true)}>
                Skeel {appUpdate.latest} · {t("Installer", "Install")}
              </button>
            ) : (
              <p role="status">{t("Skeel est à jour.", "Skeel is up to date.")}</p>
            ))}
        </div>
        {appError && <p role="alert">{appError}</p>}
        <button className="text-button" onClick={() => navigate("updates")}>
          {t("Gérer les mises à jour des skills", "Manage skill updates")} →
        </button>
      </section>
      <section>
        <h4>{t("Extensions Chrome et Firefox", "Chrome and Firefox extensions")}</h4>
        <p>
          {t(
            "Ouvrez une demande d’ajout depuis GitHub et confirmez le skill dans Skeel.",
            "Request a skill from GitHub and confirm the installation in Skeel.",
          )}
        </p>
        {handler ? (
          <p className="verified">
            <Check size={16} />
            {t("Liens skeel:// activés", "skeel:// links enabled")}
          </p>
        ) : (
          <button
            className="btn"
            disabled={busy || !isTauriRuntime()}
            onClick={() =>
              void run(async () => {
                await invoke("register_browser_link");
                setHandler(await invoke<boolean>("browser_link_status"));
              })
            }
          >
            {t("Activer les liens skeel://", "Enable skeel:// links")}
          </button>
        )}
      </section>
      <section>
        <h4>{t("Guide des agents", "Agent guide")}</h4>
        <p>
          {t(
            "À la connexion d’un éditeur, Skeel ajoute un court SKILL.md en anglais qui dirige l’agent vers le MCP. Sans dossier de skills, le serveur transmet l’instruction.",
            "When you connect an editor, Skeel adds a short English SKILL.md directing agents to the MCP server. The server provides the instruction for clients without a skills folder.",
          )}
        </p>
        {guides.length > 0 && (
          <p className="verified">
            <Check size={16} />
            {guides.map(editorName).join(", ")}
          </p>
        )}
        {conflicts.length > 0 && (
          <p>
            {t("Fichier personnel conservé", "Personal file preserved")} ·{" "}
            {conflicts.map(editorName).join(", ")}
          </p>
        )}
        {missing.length > 0 && (
          <>
            <p>
              {t("Guide manquant", "Guide missing")} · {missing.map(editorName).join(", ")}
            </p>
            <button
              className="btn"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  const issues = await invoke<string[]>("install_guides");
                  await refresh();
                  if (issues.length) setError(issues.join("\n"));
                })
              }
            >
              {t("Installer le guide", "Install guide")}
            </button>
          </>
        )}
        <button className="text-button" onClick={() => navigate("editors")}>
          {t("Gérer les éditeurs", "Manage editors")} →
        </button>
      </section>
      {error && <p role="alert">{error}</p>}
    </section>
  );
}

export function UpdatePrompt({ update }: { update: UpdateStatus }) {
  const { t, language } = useI18n();
  const { maintenance } = useWorkspace();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const close = () => maintenance.showOffer(false);
  const title = t("Mettre à jour Skeel", "Update Skeel");
  const url = "https://github.com/azksama/Skeel/releases/tag/v" + update.latest;
  async function accept() {
    setBusy(true);
    setError("");
    try {
      await invoke("accept_app_update", { version: update.latest });
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }
  return (
    <Modal title={title} onClose={close} busy={busy} className="install-modal">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (update.canInstall && !busy) void accept();
        }}
      >
        <h2>{title}</h2>
        <strong>
          Skeel {update.current} → {update.latest} ·{" "}
          {update.channel === "beta" ? t("Bêta", "Beta") : t("Stable", "Stable")} ·{" "}
          {formatBytes(update.size, language)}
        </strong>
        {update.canInstall ? (
          <p>
            {t(
              "Skeel va télécharger et vérifier le paquet, puis redémarrer. Terminez les tâches qui utilisent le MCP avant de continuer.",
              "Skeel will download and verify the package, then restart. Finish tasks that use the MCP server first.",
            )}
          </p>
        ) : (
          <p>
            {t(
              "L’installation automatique nécessite la version Windows installée par Velopack.",
              "Automatic installation requires the Velopack installation of Skeel for Windows.",
            )}
          </p>
        )}
        <CopyLine value={url} label={t("Copier le lien GitHub", "Copy GitHub link")} />
        {error && <p role="alert">{error}</p>}
        <footer className="row">
          <button type="button" className="text-button" disabled={busy} onClick={close}>
            {t("Plus tard", "Later")}
          </button>
          {error ? (
            <button
              type="button"
              className="btn"
              onClick={() => {
                close();
                void maintenance.checkApp();
              }}
            >
              {t("Vérifier à nouveau", "Check again")}
            </button>
          ) : (
            update.canInstall && (
              <button className="btn primary" disabled={busy}>
                <Download size={15} />
                {busy
                  ? t("Installation…", "Installing…")
                  : t("Installer et redémarrer", "Install and restart")}
              </button>
            )
          )}
        </footer>
      </form>
    </Modal>
  );
}
