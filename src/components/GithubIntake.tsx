import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Plus } from "lucide-react";
import { installSkill, isTauriRuntime } from "../api/tauri";
import { errorMessage } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { githubUrl } from "../lib/maintenance";
import { useWorkspace } from "../lib/workspace";
import type { RepoSource } from "../types";
import { Modal } from "./ui";
import { FolderPicker } from "./FolderPicker";

// An external URL only opens a local preview. No network request or write before consent.
function Request({ url, close }: { url: string; close: () => void }) {
  const { t } = useI18n();
  const { refresh, selectSkill, navigate, notify } = useWorkspace();
  const [choices, setChoices] = useState<RepoSource[]>([]);
  const [selection, select] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const title = t("Ajouter à Skeel", "Add to Skeel");
  const source = new URL(url);
  const [owner, repo, , ref, ...sub] = source.pathname.slice(1).split("/").map(decodeURIComponent);
  const hint = source.hash.match(/^#skeel-skill=([\w.-]+)$/)?.[1];
  source.hash = "";
  const direct = sub.length > 0 && !/^\.?skills$/i.test(sub[sub.length - 1]);
  async function submit(browse = false) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const list = await invoke<RepoSource[]>("github_skills", { url: source.href });
      if (browse || !direct || list.length > 1) {
        const matches = hint
          ? list.filter((s) => {
              const folder = s.path.split("/").pop()?.toLowerCase();
              return folder && (hint.toLowerCase() === folder || hint.toLowerCase().endsWith("-" + folder));
            })
          : [];
        setChoices([...matches, ...list.filter((s) => !matches.includes(s))]);
        if (list.length === 1 || matches.length === 1) select(githubUrl(matches[0] || list[0]));
        return;
      }
      const result = await installSkill({ source: source.href, overwrite: false });
      await refresh();
      selectSkill(result.slug);
      navigate("skills");
      notify(t("Skill installé", "Skill installed") + " · " + result.slug);
      close();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  if (choices.length) return <FolderPicker origin={source.href} initial={selection} close={close}
    choices={choices.map((s) => ({ source: githubUrl(s), label: s.path || s.repo }))}
    done={(slug) => { selectSkill(slug); navigate("skills"); close(); }} />;
  return (
    <Modal title={title} onClose={close} busy={busy} className="install-modal github-intake">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <h2>{title}</h2>
        <div className="github-origin">
          <strong>
            {owner}/{repo}
          </strong>
          <code>{hint ? "HEAD · " + hint : (ref || "HEAD") + " · " + (sub.join("/") || "/")}</code>
        </div>
        <p>
          {t(
            "Vérifiez l’auteur avant d’ajouter ces instructions et scripts à votre bibliothèque. Aucun fichier existant ne sera remplacé.",
            "Check the author before adding these instructions and scripts to your library. Existing files will be preserved.",
          )}
        </p>
        <small>{t("Les agents connectés au MCP pourront lire ce skill, même si le dépôt est privé.", "Connected MCP agents can read this skill even if the repository is private.")}</small>
        {error && <p role="alert">{error}</p>}
        <footer className="row">
          <button type="button" className="text-button" disabled={busy} onClick={close}>
            {t("Annuler", "Cancel")}
          </button>
          {direct && (
            <button type="button" className="text-button" disabled={busy} onClick={() => void submit(true)}>
              {t("Voir les skills", "View skills")}
            </button>
          )}
          <button type="submit" className="btn primary" disabled={busy}>
            <Plus size={16} />
            {busy
              ? t("En cours…", "Working…")
              : direct
                ? title
                : t("Voir les skills", "View skills")}
          </button>
        </footer>
      </form>
    </Modal>
  );
}

export default function GithubIntake() {
  const { notify } = useWorkspace();
  const [pending, setPending] = useState<string[]>([]);
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let live = true;
    const take = async () => {
      if (!live) return;
      try {
        const urls = await invoke<string[]>("take_install_links");
        if (live && urls.length) setPending((old) => [...new Set([...old, ...urls])].slice(0, 12));
      } catch (e) {
        if (live) notify(errorMessage(e), true);
      }
    };
    const stop = listen("skeel-incoming", take);
    // A suspended webview may miss the event while the native queue retains the request.
    window.addEventListener("focus", take);
    void stop.then(take).catch((e) => {
      if (live) notify(errorMessage(e), true);
    });
    return () => {
      live = false;
      window.removeEventListener("focus", take);
      void stop.then(
        (dispose) => dispose(),
        () => {},
      );
    };
  }, [notify]);
  return pending.length ? (
    <Request key={pending[0]} url={pending[0]} close={() => setPending((q) => q.slice(1))} />
  ) : null;
}
