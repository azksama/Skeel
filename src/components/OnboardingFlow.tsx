import { useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft, ArrowUpRight, Check, ChevronRight } from "lucide-react";
import { estimateOnboardingSavings, importSkills, installMcp } from "../api/tauri";
import { errorMessage, platformLabel, transportLabel } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { stdioLine } from "../lib/mcpInstructions";
import { editorName, useWorkspace, type View } from "../lib/workspace";
import type { ImportReport, OnboardingSavingsEstimate } from "../types";
import { Brand, ConnectionIllustration, WelcomeIllustration } from "./SkeelLogo";
import { Checkbox, DeleteSources, Report, SourceGroups, useSources } from "./Sources";
import SavingsEstimate from "./SavingsEstimate";
import { Autostart, CopyButton, Transport } from "./ui";

type Step = 1 | 2 | 3 | 4;
type Finish = (slug: string | null, destination: View) => Promise<void>;

export default function OnboardingFlow({ onFinish }: { onFinish: Finish }) {
  const { t, language, count } = useI18n();
  const { settings, status, save, editors, refresh } = useWorkspace();
  const [step, setStep] = useState<Step>(1);
  const [backward, setBackward] = useState(false);
  const detected = editors.filter((h) => h.detected);
  const [selection, setSelection] = useState(() => new Set(
    detected.filter((h) => !h.mcpInstalled).slice(0, 5).map((h) => h.id),
  ));
  const [transport, setTransport] = useState(settings.preferredTransport);
  const [httpPort, setHttpPort] = useState(String(settings.port));
  const [connected, setConnected] = useState(new Set<string>());
  const [report, setReport] = useState<ImportReport>();
  const [estimate, setEstimate] = useState<OnboardingSavingsEstimate>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const sources = useSources();
  const heading = useRef<HTMLHeadingElement>(null);
  const n = sources.selected.size;
  const remove = settings.deleteSourcesOnImport;
  const selectedEditors = detected.filter((e) => selection.has(e.id));
  const canConnect = detected.filter((e) => !e.mcpInstalled);
  const steps = [t("Langue", "Language"), t("Connexion MCP", "MCP connection"), "Import", t("Bilan", "Summary")];
  const titles = [
    t("Bienvenue dans Skeel", "Welcome to Skeel"),
    t("Connectez vos éditeurs", "Connect your editors"),
    t("Importez vos skills", "Import your skills"),
    t("Skeel est prêt", "Skeel is ready"),
  ];
  const descriptions = [
    t("Réunissez vos skills et utilisez-les dans tous vos éditeurs.", "Bring your skills together and use them in all your editors."),
    t("Choisissez les outils qui auront accès à votre bibliothèque via MCP.", "Choose which tools can access your library over MCP."),
    t(`${count(sources.all.length, "skill")} ${sources.all.length > 1 ? "trouvés" : "trouvé"}. Sélectionnez les fichiers à copier.`,
      `${count(sources.all.length, "skill")} found. Select the files to copy.`),
    t("Relancez les éditeurs ouverts pour charger leur nouvelle configuration.", "Restart open editors to load their new configuration."),
  ];
  const example = estimate?.exampleSlug ?? estimate?.exampleName;
  const prompt = t(`Avec Skeel, cherche le skill « ${example} » et résume ses instructions.`,
    `Use Skeel to find the “${example}” skill and summarize its instructions.`);

  useLayoutEffect(() => { heading.current?.focus(); }, [step]);

  function goBack(destination: Step) {
    setBackward(true);
    setError("");
    setStep(destination);
  }

  async function run(task: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await task();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function connect() {
    await save({ preferredTransport: transport });
    const successful = new Set(connected);
    const failed = new Set<string>();
    const messages: string[] = [];
    for (const editor of selectedEditors) {
      try {
        const result = await installMcp(editor.id, transport);
        if (!result.installed) throw new Error(result.message);
        successful.add(editor.id);
      } catch (e) {
        failed.add(editor.id);
        messages.push(`${editor.name} — ${errorMessage(e)}`);
      }
    }
    setConnected(successful);
    setSelection(failed);
    await refresh();
    if (messages.length) setError(messages.join("\n"));
    else setStep(3);
  }

  async function doImport() {
    const result = await importSkills({ skillPaths: [...sources.selected], overwrite: false, deleteSources: remove });
    setReport(result);
    const slugs = [...new Set(result.items.flatMap((item) =>
      item.status === "imported" && item.slug ? [item.slug] : []))];
    await refresh();
    if (slugs.length === 0) {
      if (!result.errorCount && !result.skippedCount) await onFinish(null, "skills");
      return;
    }
    try {
      const comparison = await estimateOnboardingSavings(slugs);
      if (comparison.skillsCount > 0) setEstimate(comparison);
    } catch (e) {
      setError(t("Estimation indisponible.", "Estimate unavailable.") + " " + errorMessage(e));
    }
    setStep(4);
  }

  const next = [
    () => { setStep(2); return Promise.resolve(); },
    connect,
    doImport,
    () => onFinish(estimate?.exampleSlug ?? null, "skills"),
  ][step - 1];
  const primary = [
    t("Continuer", "Continue"),
    selectedEditors.length ? t("Connecter ", "Connect ") + count(selectedEditors.length, "éditeur", "editor") : t("Continuer", "Continue"),
    remove ? t(`Importer et supprimer (${n})`, `Import and delete (${n})`) : t("Importer ", "Import ") + count(n, "skill"),
    t("Ouvrir Skeel", "Open Skeel"),
  ][step - 1];

  return (
    <main className="onboarding split">
      <aside className="identity rail">
        <Brand size={24} />
        {step === 1 && <WelcomeIllustration />}
        {(step === 2 || step === 3) && <ConnectionIllustration importing={step === 3} />}
        {step === 4 && (estimate ? <SavingsEstimate estimate={estimate} /> : <WelcomeIllustration />)}
      </aside>
      <div className="wizard">
        <ol className="steps" aria-label={t("Configuration initiale", "Initial setup")}>
          {steps.map((label, index) => (
            <li key={index} aria-current={index + 1 === step ? "step" : undefined}>
              {index + 1 < step && <Check size={14} />}
              {index + 1 < step && step < 4
                ? <button type="button" disabled={busy} onClick={() => goBack((index + 1) as Step)}>{label}</button>
                : label}
              {index < 3 && <ChevronRight className="step-arrow" size={14} />}
            </li>
          ))}
        </ol>
        <section key={step} className={`step step-${step}${backward ? " backward" : ""}`}>
          <h1 tabIndex={-1} ref={heading}>{titles[step - 1]}</h1>
          <p>{descriptions[step - 1]}</p>
          {!status.running && (
            <form className="notice port-recovery" onSubmit={(event) => {
              event.preventDefault();
              void run(() => save({ port: Number(httpPort) }));
            }}>
              <label className="field">{t("Serveur HTTP inactif · Port HTTP", "HTTP server offline · HTTP port")}
                <input type="number" min={1024} max={65535} value={httpPort} required onChange={(e) => setHttpPort(e.target.value)} />
              </label>
              <button type="submit" className="btn" disabled={busy}>{t("Réessayer", "Retry")}</button>
            </form>
          )}
          {error && <p className="notice" role="alert">{error}</p>}
          {step === 1 && <>
            <fieldset className="language-cards" disabled={busy}>
              <legend>{t("Langue de l’application", "App language")}</legend>
              {(["fr", "en"] as const).map((lang) => (
                <label key={lang}>
                  <input type="radio" name="language" value={lang} checked={language === lang}
                    onChange={() => void run(() => save({ language: lang }))} />
                  {lang === "fr" ? "Français" : "English"}
                  {navigator.language.startsWith(lang) &&
                    <small>{t("Langue de ", "Language of ")}{platformLabel(status.platform)}</small>}
                </label>
              ))}
            </fieldset>
            <Autostart mode="welcome" />
          </>}
          {step === 2 && <>
            <div className="row onboarding-transport">
              <Transport value={transport} onChange={setTransport} disabled={busy} />
              <code className="ellipsis" title={transport === "stdio" ? stdioLine(status) : status.httpUrl}>
                {transport === "stdio" ? [status.stdioCommand.split(/[\\/]/).pop(), ...status.stdioArgs].join(" ") : status.httpUrl}
              </code>
            </div>
            <div className="row editor-select">
              <h4>{count(detected.length, "éditeur", "editor")} {t(detected.length > 1 ? "détectés" : "détecté", "detected")}</h4>
              <button type="button" className="text-button" disabled={busy || !canConnect.length}
                onClick={() => setSelection(selection.size === canConnect.length ? new Set() : new Set(canConnect.map((e) => e.id)))}>
                {selection.size === canConnect.length ? t("Tout désélectionner", "Deselect all") : t("Tout sélectionner", "Select all")}
              </button>
            </div>
            <div className="editor-checks">
              {detected.map((editor) => (
                <label key={editor.id} title={editor.mcpConfigPath}>
                  <Checkbox label={editor.name} checked={selection.has(editor.id) || editor.mcpInstalled}
                    disabled={busy || editor.mcpInstalled} onChange={(checked) => {
                      const ids = new Set(selection);
                      if (checked) ids.add(editor.id);
                      else ids.delete(editor.id);
                      setSelection(ids);
                    }} />
                  <span className="ellipsis">{editorName(editor)}</span>
                  {editor.mcpInstalled && <small>{t("Connecté", "Connected")}</small>}
                </label>
              ))}
            </div>
            <p className="editor-note">{t("Skeel sauvegarde chaque configuration existante avant de la modifier.",
              "Skeel backs up each existing configuration before changing it.")}</p>
          </>}
          {step === 3 && <>
            {report && <Report report={report} />}
            <SourceGroups sources={sources} compact disabled={busy} />
            <DeleteSources disabled={busy} onSaving={setBusy} />
          </>}
          {step === 4 && report && <>
            <div className="summary-rows">
              <div><Check size={16} />{count(connected.size, "éditeur", "editor")} {t(connected.size > 1 ? "connectés" : "connecté", "connected")}
                <span>{connected.size > 0 && transportLabel(transport)}</span></div>
              <div><Check size={16} />{count(estimate?.skillsCount ?? report.importedCount, "skill")} {t(report.importedCount > 1 ? "importés" : "importé", "imported")}
                <span>{report.skippedCount > 0 && count(report.skippedCount, "doublon", "duplicate")}</span></div>
              <div><Check size={16} />{t("Dossiers d’origine", "Original folders")}
                <span>{report.deletedCount ? t(`${report.deletedCount} supprimés`, `${report.deletedCount} deleted`) : t("Conservés", "Kept")}</span></div>
            </div>
            {(report.errorCount > 0 || (remove && report.deletedCount < report.importedCount))
              && <Report report={report} />}
            {example && <>
              <h4>{t("Premier essai avec votre agent", "Try it with your agent")}</h4>
              <div className="prompt-sample">{prompt}<CopyButton iconOnly value={prompt} /></div>
            </>}
          </>}
        </section>
        <footer className="wizard-footer">
          {step === 1 && <button type="button" className="text-button" disabled={busy}
            onClick={() => void run(() => onFinish(null, "skills"))}>{t("Passer la configuration", "Skip setup")}</button>}
          {(step === 2 || step === 3) && <>
            <button type="button" className="text-button" disabled={busy}
              onClick={() => goBack(step === 3 ? 2 : 1)}>
              <ArrowLeft size={14} />{t("Retour", "Back")}
            </button>
            <button type="button" className="text-button" disabled={busy}
              onClick={() => void run(() => onFinish(null, "skills"))}>{t("Plus tard", "Later")}</button>
          </>}
          {step === 4 && <button type="button" className="text-button" disabled={busy}
            onClick={() => void run(() => onFinish(estimate?.exampleSlug ?? null, "playground"))}>
            {t("Tester dans le Playground", "Try in Playground")}<ArrowUpRight size={15} />
          </button>}
          <button type="button" className="btn primary" disabled={busy || (step === 3 && !n)}
            onClick={() => { setBackward(false); void run(next); }}>{busy ? t("En cours…", "Working…") : primary}</button>
        </footer>
      </div>
    </main>
  );
}
