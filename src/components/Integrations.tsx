import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowUpRight, Check, Download, Github, Globe, Puzzle, RefreshCw, Terminal } from "lucide-react";
import { isTauriRuntime } from "../api/tauri";
import { useI18n } from "../lib/i18n";
import { errorMessage } from "../lib/format";
import { displayPath, useWorkspace } from "../lib/workspace";
import { CopyLine, Modal, Switch } from "./ui";

type Engine = "chromium" | "firefox";
type Browser = { id: string; name: string; engine: Engine; page: string; executable?: string };
type Account = {
  linked: boolean;
  cliAvailable: boolean;
  sessionOnly: boolean;
  login?: string;
  remaining?: number;
  limit?: number;
  reset?: number;
  error?: string;
};

function SyncOption() {
  const { t } = useI18n();
  const { settings, save, harnesses } = useWorkspace();
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const title = t("Synchroniser les skills des éditeurs", "Sync editor skills");
  const folders = [
    ...new Set(
      harnesses.filter((h) => h.id !== "workspace-custom" && h.detected).flatMap((h) => h.skillsDirs),
    ),
  ];
  async function change(enabled: boolean) {
    setBusy(true);
    setError("");
    try {
      await save({ syncHarnessSkills: enabled });
      setConfirm(false);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="sync-option">
      <Switch
        label={title}
        checked={!!settings.syncHarnessSkills}
        disabled={busy}
        onChange={(next) => {
          if (next) setConfirm(true);
          else void change(false);
        }}
        description={t(
          "Skeel importe les skills actuels et futurs, puis retire les copies vérifiées de vos éditeurs.",
          "Skeel imports existing and future skills, then removes verified copies from your editors.",
        )}
      />
      {!confirm && error && <p role="alert">{error}</p>}
      {confirm && (
        <Modal
          title={title}
          onClose={() => setConfirm(false)}
          busy={busy}
          className="install-modal sync-review"
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void change(true);
            }}
          >
            <h2>{title}</h2>
            <p>
              {t(
                "Tant que Skeel est ouvert, tous les dossiers de skills des éditeurs sont concernés, même pour les skills non sélectionnés à l’import. Les dossiers de projets sont exclus.",
                "While Skeel is open, this covers every editor skills folder, including skills you did not select during import. Project folders are excluded.",
              )}
            </p>
            <p>
              {t(
                "Les originaux vérifiés sont déplacés vers backups/harnesses dans Skeel. Les conflits, liens et guides restent en place.",
                "Verified originals move to backups/harnesses in Skeel. Conflicts, links and guides stay in place.",
              )}
            </p>
            {folders.length > 0 && (
              <ul tabIndex={0} className="batch-review">
                {folders.map((f) => (
                  <li key={f}>
                    <code>{displayPath(f)}</code>
                  </li>
                ))}
              </ul>
            )}
            {error && <p role="alert">{error}</p>}
            <footer className="row">
              <button type="button" className="text-button" disabled={busy} onClick={() => setConfirm(false)}>
                {t("Annuler", "Cancel")}
              </button>
              <button className="btn primary" disabled={busy}>
                {t("Activer la synchronisation", "Enable sync")}
              </button>
            </footer>
          </form>
        </Modal>
      )}
    </section>
  );
}

function GithubAccount() {
  const { t, number, language } = useI18n();
  const [account, setAccount] = useState<Account>();
  const [dialog, show] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const title = t("Connecter GitHub", "Connect GitHub");
  async function run(
    cmd: "github_account" | "disconnect_github" | "connect_github" | "open_github_token_page",
    token?: string,
  ) {
    setBusy(true);
    setError("");
    try {
      if (cmd === "open_github_token_page") {
        await invoke(cmd);
        return;
      }
      const result = await invoke<Account>(cmd, cmd === "connect_github" ? { token: token ?? null } : {});
      setAccount(result);
      if (cmd !== "github_account" || result.linked) show(false);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    if (isTauriRuntime()) void run("github_account");
  }, []);
  const diagnostic = error || (account?.error ? errorMessage(account.error) : "");
  return (
    <section className="github-account">
      <div className="row">
        <h4>
          <Github size={17} /> GitHub{" "}
          {account?.login && (
            <span className="verified">
              <Check size={15} />@{account.login}
            </span>
          )}
        </h4>
        {account?.linked ? (
          <div className="actions">
            <button
              type="button"
              className="icon-btn"
              disabled={busy}
              aria-label={t("Actualiser", "Refresh")}
              onClick={() => void run("github_account")}
            >
              <RefreshCw size={16} />
            </button>
            <button
              type="button"
              className="text-button"
              disabled={busy}
              onClick={() => void run("disconnect_github")}
            >
              {t("Déconnecter", "Disconnect")}
            </button>
          </div>
        ) : (
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() => {
              setError("");
              show(true);
              if (isTauriRuntime()) void run("github_account");
            }}
          >
            {title}
          </button>
        )}
      </div>
      {account?.linked ? (
        <>
          {account.remaining != null && account.limit != null && (
            <p role="status">
              {t("{left} requêtes restantes sur {limit}", "{left} of {limit} requests left", {
                left: number(account.remaining),
                limit: number(account.limit),
              })}
              {account.reset &&
                " · " +
                  t("Renouvellement à {time}", "Resets at {time}", {
                    time: new Date(account.reset * 1000).toLocaleTimeString(language, {
                      hour: "2-digit",
                      minute: "2-digit",
                    }),
                  })}
            </p>
          )}
        </>
      ) : (
        <p>
          {t(
            "Augmentez le quota de l’API GitHub pour les installations et mises à jour.",
            "Get a higher GitHub API quota for installs and updates.",
          )}
        </p>
      )}
      {!dialog && diagnostic && <p role="alert">{diagnostic}</p>}
      {dialog && (
        <Modal
          title={title}
          className="install-modal github-connect"
          busy={busy}
          onClose={() => {
            show(false);
            setError("");
          }}
        >
          <form
            autoComplete="off"
            onSubmit={(event) => {
              event.preventDefault();
              const field = event.currentTarget.elements.namedItem("personal") as HTMLInputElement;
              const token = field.value.trim();
              field.value = "";
              if (token) void run("connect_github", token);
            }}
          >
            <h2>{title}</h2>
            <div className="github-cli">
              <button
                className={account?.cliAvailable ? "btn primary" : "btn"}
                type="button"
                disabled={busy || !isTauriRuntime()}
                onClick={() => void run(account?.cliAvailable ? "connect_github" : "github_account")}
              >
                <Terminal size={16} />
                {account?.cliAvailable
                  ? t("Utiliser le compte GitHub CLI", "Use GitHub CLI account")
                  : t("Rechercher GitHub CLI", "Find GitHub CLI")}
              </button>
              <small aria-live="polite">
                {account?.cliAvailable
                  ? t("Si nécessaire, lancez gh auth login dans le terminal.", "If needed, run gh auth login in a terminal.")
                  : busy ? t("Recherche…", "Searching…") : t("GitHub CLI introuvable aux emplacements habituels.", "GitHub CLI was not found in the usual locations.")}
              </small>
            </div>
            <p>
              {t(
                "Créez un jeton à permissions fines avec l’accès en lecture aux dépôts publics uniquement. Ne cochez aucune permission supplémentaire.",
                "Create a fine-grained token with read-only access to public repositories. Leave all additional permissions unchecked.",
              )}
            </p>
            <button
              type="button"
              className="text-button"
              disabled={busy || !isTauriRuntime()}
              onClick={() => void run("open_github_token_page")}
            >
              {t("Créer un jeton sur GitHub", "Create token on GitHub")}
              <ArrowUpRight size={16} />
            </button>
            <label className="field">
              {t("Jeton GitHub", "GitHub token")}
              <input
                type="password"
                name="personal"
                disabled={busy}
                autoComplete="new-password"
                spellCheck={false}
                required
                maxLength={512}
                placeholder="github_pat_…"
              />
            </label>
            <small>
              {account?.sessionOnly
                ? t("Connexion pour cette session seulement.", "Connected for this session only.")
                : t(
                    "Le jeton est conservé dans le Gestionnaire d’identifiants Windows.",
                    "The token is stored in Windows Credential Manager.",
                  )}
            </small>
            {diagnostic && <p role="alert">{diagnostic}</p>}
            <footer className="row">
              <button
                type="button"
                className="text-button"
                disabled={busy}
                onClick={() => {
                  show(false);
                  setError("");
                }}
              >
                {t("Annuler", "Cancel")}
              </button>
              <button className="btn primary" type="submit" disabled={busy || !isTauriRuntime()}>
                {busy ? t("En cours…", "Working…") : title}
              </button>
            </footer>
          </form>
        </Modal>
      )}
    </section>
  );
}

const manual: Browser[] = [
  { id: "", name: "Chromium", engine: "chromium", page: "chrome://extensions/" },
  { id: "", name: "Firefox", engine: "firefox", page: "about:debugging#/runtime/this-firefox" },
];

function BrowserExtensions() {
  const { t } = useI18n();
  const [browsers, setBrowsers] = useState<Browser[]>([]);
  const [handler, setHandler] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [prepared, setPrepared] = useState<{ browser: Browser; path: string }>();
  const native = isTauriRuntime();
  async function run(task: () => Promise<void>) {
    setError("");
    setBusy(true);
    try {
      await task();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  async function scan() {
    const [list, registered] = await Promise.all([
      invoke<Browser[]>("detect_browsers"),
      invoke<boolean>("browser_link_status"),
    ]);
    setBrowsers(list);
    setHandler(registered);
  }
  useEffect(() => {
    if (native) void run(scan);
  }, [native]);
  const install = (browser: Browser) =>
    void run(async () => {
      const path = await invoke<string>("prepare_extension", { engine: browser.engine });
      setPrepared({ browser, path });
    });
  const enable = (
    <button
      type="button"
      className="text-button"
      disabled={busy || !native}
      onClick={() =>
        void run(async () => {
          await invoke("register_browser_link");
          setHandler(await invoke<boolean>("browser_link_status"));
        })
      }
    >
      {t("Activer les liens skeel://", "Enable skeel:// links")}
    </button>
  );
  const firefox = prepared?.browser.engine === "firefox";
  const title = t("Extension pour {browser}", "Extension for {browser}", {
    browser: prepared?.browser.name || "",
  });
  const option = (b: Browser) => (
    <div className="row browser-item" key={b.id || b.name} title={b.executable && displayPath(b.executable)}>
      <div>
        <Globe size={16} />
        <strong>{b.name}</strong>
        {b.id && <small>{b.engine === "chromium" ? "Chromium" : "Firefox"}</small>}
      </div>
      <button
        className="btn"
        type="button"
        disabled={busy || !native}
        onClick={() => install(b)}
        aria-label={t("Installer", "Install") + " · " + b.name}
      >
        <Download size={15} />
        {t("Installer", "Install")}
      </button>
    </div>
  );
  return (
    <section className="browser-extensions">
      <div className="row">
        <h4>
          <Puzzle size={17} />
          {t("Extensions de navigateur", "Browser extensions")}
        </h4>
        <button
          type="button"
          className="icon-btn"
          disabled={busy || !native}
          aria-label={t("Actualiser", "Refresh")}
          onClick={() => void run(scan)}
        >
          <RefreshCw size={16} />
        </button>
      </div>
      <p>
        {t(
          "Ajoutez des skills depuis GitHub, skills.sh et les annuaires compatibles.",
          "Add skills from GitHub, skills.sh and supported directories.",
        )}
      </p>
      {handler ? (
        <p className="verified">
          <Check size={14} />
          {t("Liens skeel:// activés", "skeel:// links enabled")}
        </p>
      ) : (
        enable
      )}
      {browsers.length > 0 && <div>{browsers.map(option)}</div>}
      <details open={!browsers.length}>
        <summary>{t("Navigateur non détecté", "Browser not detected")}</summary>
        {manual.map(option)}
      </details>
      {!prepared && error && <p role="alert">{error}</p>}
      {prepared && (
        <Modal
          title={title}
          className="install-modal extension-guide"
          busy={busy}
          onClose={() => {
            setPrepared(undefined);
            setError("");
          }}
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              setPrepared(undefined);
              setError("");
            }}
          >
            <h2>{title}</h2>
            {!handler && enable}
            <p>
              {t("1. Ouvrez cette adresse dans votre navigateur.", "1. Open this address in your browser.")}
            </p>
            <CopyLine value={prepared.browser.page} label={t("Copier le lien", "Copy link")} />
            {prepared.browser.id && (
              <button
                type="button"
                className="text-button"
                disabled={busy}
                onClick={() => void run(() => invoke("open_extension_page", { id: prepared.browser.id }))}
              >
                {t("Ouvrir {browser}", "Open {browser}", { browser: prepared.browser.name })}
                <ArrowUpRight size={15} />
              </button>
            )}
            <p>
              {firefox
                ? t(
                    "2. Cliquez sur « Charger un module complémentaire temporaire » et sélectionnez ce fichier.",
                    "2. Click “Load Temporary Add-on” and select this file.",
                  )
                : t(
                    "2. Activez le mode développeur, puis cliquez sur « Charger l’extension non empaquetée » et sélectionnez ce dossier.",
                    "2. Enable developer mode, click “Load unpacked” and select this folder.",
                  )}
            </p>
            <CopyLine value={prepared.path} label={t("Copier le chemin", "Copy path")} />
            <small>
              {firefox
                ? t(
                    "Rechargez le module après chaque redémarrage du navigateur.",
                    "Load the add-on again after each browser restart.",
                  )
                : t(
                    "Conservez ce dossier tant que vous utilisez l’extension.",
                    "Keep this folder while you use the extension.",
                  )}
            </small>
            {error && <p role="alert">{error}</p>}
            <footer className="row">
              <button className="btn primary" disabled={busy}>
                {t("Fermer", "Close")}
              </button>
            </footer>
          </form>
        </Modal>
      )}
    </section>
  );
}

export default function Integrations({ setup = false }: { setup?: boolean }) {
  const { t } = useI18n();
  return (
    <div className={"maintenance integrations " + (setup ? "setup-options" : "reading settings-main")}>
      {!setup && (
        <header>
          <h2>{t("Intégrations", "Integrations")}</h2>
        </header>
      )}
      <SyncOption />
      <GithubAccount />
      <BrowserExtensions />
    </div>
  );
}
