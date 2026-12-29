import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getServerStatus, getSettings, listSkills, saveSettings, scanHarnesses, setAutostartEnabled } from "./api/tauri";
import ActivityView from "./components/ActivityView";
import ImportView from "./components/ImportView";
import McpInstallView from "./components/McpInstallView";
import OnboardingFlow from "./components/OnboardingFlow";
import PlaygroundView from "./components/PlaygroundView";
import SettingsModal from "./components/SettingsModal";
import { Brand } from "./components/SkeelLogo";
import SkillsView from "./components/SkillsView";
import ToastContainer, { type ToastItem } from "./components/Toast";
import TopNav from "./components/TopNav";
import { errorMessage } from "./lib/format";
import { LanguageContext } from "./lib/i18n";
import { orderEditors, WorkspaceContext, type View } from "./lib/workspace";
import type { AppSettings, HarnessStatus, ServerStatus, SkillMeta } from "./types";

const views = {
  skills: SkillsView,
  import: ImportView,
  editors: McpInstallView,
  playground: PlaygroundView,
  activity: ActivityView,
};

export default function App() {
  const [settings, setSettings] = useState<AppSettings>();
  const [status, setStatus] = useState<ServerStatus>();
  const [skills, setSkills] = useState<SkillMeta[]>([]);
  const [harnesses, setHarnesses] = useState<HarnessStatus[]>([]);
  const [view, setView] = useState<View>("skills");
  const [selectedSlug, selectSkill] = useState<string | null>(null);
  const [modal, setModal] = useState(false);
  const [replay, setReplay] = useState(false);
  const [bootError, setBootError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const currentSettings = useRef<AppSettings | null>(null);
  const writes = useRef(Promise.resolve());
  const requestId = useRef(0);
  const statusRequest = useRef(0);
  const toastId = useRef(0);
  const editors = useMemo(() => orderEditors(harnesses), [harnesses]);

  const dismiss = useCallback((id: string) => {
    setToasts((items) => items.filter((toast) => toast.id !== id));
  }, []);
  const notify = useCallback((message: string, error = false) => {
    const id = String(++toastId.current);
    setToasts((items) => [...items.slice(-2), { id, kind: error ? "error" : "success", message }]);
    window.setTimeout(() => dismiss(id), error ? 8000 : 3600);
  }, [dismiss]);

  useEffect(() => {
    let cancelled = false;
    setBootError("");
    void Promise.all([getSettings(), getServerStatus(), listSkills(), scanHarnesses()])
      .then(([prefs, server, library, sources]) => {
        if (cancelled) return;
        currentSettings.current = prefs;
        setSettings(prefs);
        setStatus(server);
        setSkills(library);
        setHarnesses(sources);
      })
      .catch((e) => { if (!cancelled) setBootError(errorMessage(e)); });
    return () => { cancelled = true; };
  }, [attempt]);

  useEffect(() => {
    document.documentElement.lang = settings?.language ?? "fr";
  }, [settings?.language]);

  const refreshStatus = useCallback(async () => {
    const id = ++statusRequest.current;
    try {
      const server = await getServerStatus();
      if (id === statusRequest.current) setStatus(server);
    } catch (e) {
      notify(errorMessage(e), true);
    }
  }, [notify]);

  const refresh = useCallback(async () => {
    const id = ++requestId.current;
    const results = await Promise.allSettled([listSkills(), scanHarnesses(), refreshStatus()]);
    if (id !== requestId.current) return;
    if (results[0].status === "fulfilled") setSkills(results[0].value);
    if (results[1].status === "fulfilled") setHarnesses(results[1].value);
    for (const result of results) if (result.status === "rejected") notify(errorMessage(result.reason), true);
  }, [refreshStatus, notify]);

  useEffect(() => {
    if (!settings) return;
    const onFocus = () => { void refreshStatus(); };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [settings, refreshStatus]);

  // Le backend reçoit l’objet complet. Sérialiser les modifications des différents volets.
  const save = useCallback((patch: Partial<AppSettings>) => {
    const pending = writes.current.then(async () => {
      const previous = currentSettings.current!;
      const saved = await saveSettings({ ...previous, ...patch });
      currentSettings.current = saved;
      setSettings(saved);
      if (patch.port !== undefined) await refreshStatus();
    });
    writes.current = pending.catch(() => undefined);
    return pending;
  }, [refreshStatus]);

  if (!settings || !status) {
    return (
      <main className="boot" role="status">
        <Brand size={28} />
        {bootError && <>
          <p role="alert">{bootError}</p>
          <button type="button" className="btn" onClick={() => setAttempt((v) => v + 1)}>Réessayer</button>
        </>}
      </main>
    );
  }

  const toggleAutostart = async () => {
    if (autostartBusy) return;
    setAutostartBusy(true);
    try {
      const autostartEnabled = await setAutostartEnabled(!status.autostartEnabled);
      ++statusRequest.current;
      setStatus((s) => s && { ...s, autostartEnabled });
    } finally {
      setAutostartBusy(false);
    }
  };

  function navigate(next: View) {
    setModal(false);
    setView(next);
    if (next === "skills" && status?.skillsCount !== skills.length) void refresh();
  }

  const Component = views[view];
  return (
    <LanguageContext.Provider value={settings.language}>
      <WorkspaceContext.Provider value={{
        settings, status, skills, harnesses, editors, selectedSlug, selectSkill, navigate,
        showSettings: () => { setModal(true); void refreshStatus(); }, refresh, refreshStatus,
        save, autostartBusy, toggleAutostart, notify,
      }}>
        {!settings.onboardingCompleted || replay ? (
          <OnboardingFlow onFinish={async (slug, destination) => {
            await save({ onboardingCompleted: true });
            selectSkill(slug);
            navigate(destination);
            setReplay(false);
          }} />
        ) : (
          <div className="app-shell">
            <TopNav current={view} />
            <main className="view" key={view}><Component /></main>
            {modal && <SettingsModal onClose={() => setModal(false)} onReplay={() => {
              setModal(false);
              setReplay(true);
            }} />}
          </div>
        )}
        <ToastContainer toasts={toasts} onDismiss={dismiss} />
      </WorkspaceContext.Provider>
    </LanguageContext.Provider>
  );
}
