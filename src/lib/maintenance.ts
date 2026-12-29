import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime } from "../api/tauri";
import type { AppSettings, HarnessStatus, RepoSource, SkillMeta, SkillVersion, UpdateStatus } from "../types";
import { errorMessage } from "./format";
import { version } from "../../package.json";

export const appVersion = version;
const intervalMs = 6 * 60 * 60 * 1000;

export function githubUrl(source: RepoSource) {
  const sub = source.path.split("/").map(encodeURIComponent).join("/");
  return (
    "https://github.com/" +
    source.repo +
    (source.branch === "HEAD" && !sub
      ? ""
      : "/tree/" + encodeURIComponent(source.branch) + (sub ? "/" + sub : ""))
  );
}

export function copiesIn(harnesses: HarnessStatus[]) {
  return harnesses.flatMap((h) =>
    h.discoveredSkills
      .filter((s) => s.copyState || s.alreadyInStore)
      .map((s) => ({ ...s, editor: h.name, storedSlug: s.storedSlug || s.slug })),
  );
}

export function useMaintenance(
  settings: AppSettings | undefined,
  skills: SkillMeta[],
  refresh: () => Promise<void>,
  notify: (message: string, error?: boolean) => void,
) {
  const [versions, setVersions] = useState<SkillVersion[]>([]);
  const [checkingSkills, setCheckingSkills] = useState(false);
  const [lastChecked, setLastChecked] = useState<Date>();
  const [appUpdate, setAppUpdate] = useState<UpdateStatus>();
  const [checkingApp, setCheckingApp] = useState(false);
  const [appError, setAppError] = useState("");
  const [offer, showOffer] = useState(false);
  const online = useRef(false);
  const localPending = useRef(false);
  const request = useRef(0);
  const appRequest = useRef(0);
  const enabled = settings?.onboardingCompleted && settings.checkSkillUpdates;
  const checkAppUpdates = settings?.onboardingCompleted && settings.checkAppUpdates;
  const channel = settings?.updateChannel ?? "stable";

  const checkSkills = useCallback(
    async function check(network = true, auto = false): Promise<void> {
      if (!isTauriRuntime()) return;
      if (online.current) {
        // An import, refresh or removal can finish while a remote check is in progress.
        if (!network) localPending.current = true;
        return;
      }
      online.current = network;
      const id = ++request.current;
      if (network) setCheckingSkills(true);
      try {
        const next = await invoke<SkillVersion[]>("skill_versions", { online: network, automatic: auto });
        if (request.current !== id) return;
        if (network) setLastChecked(new Date());
        setVersions((old) =>
          network
            ? next
            : next.map((v) => {
                const prev = old.find((p) => p.slug === v.slug);
                return v.state === "unchecked" &&
                  prev?.digest === v.digest &&
                  prev.kind === v.kind &&
                  prev.revision === v.revision &&
                  prev.source?.repo === v.source?.repo &&
                  prev.source?.branch === v.source?.branch &&
                  prev.source?.path === v.source?.path
                  ? { ...prev, automatic: v.automatic }
                  : v;
              }),
        );
        if (network && next.some((v) => v.state === "updated")) await refresh();
      } catch (e) {
        if (!auto) notify(errorMessage(e), true);
      } finally {
        if (network) {
          online.current = false;
          setCheckingSkills(false);
          if (localPending.current) {
            localPending.current = false;
            await check(false);
          }
        }
      }
    },
    [notify, refresh],
  );

  const checkApp = useCallback(
    async (interactive = true) => {
      const id = ++appRequest.current;
      setCheckingApp(true);
      setAppError("");
      try {
        const data = isTauriRuntime()
          ? await invoke<UpdateStatus>("check_app_update")
          : { current: version, latest: null, channel, size: 0, canInstall: false };
        if (id !== appRequest.current) return;
        setAppUpdate(data);
        if (data.latest) showOffer(true);
      } catch (e) {
        if (id !== appRequest.current) return;
        setAppError(errorMessage(e));
        if (interactive) notify(errorMessage(e), true);
      } finally {
        if (id === appRequest.current) setCheckingApp(false);
      }
    },
    [channel, notify],
  );

  useEffect(() => {
    if (!skills.length) {
      ++request.current;
      if (online.current) localPending.current = true;
      setVersions([]);
      return;
    }
    const timer = window.setTimeout(() => void checkSkills(false), 80);
    return () => clearTimeout(timer);
  }, [skills, checkSkills]);
  useEffect(() => {
    if (!enabled) return;
    const run = () => void checkSkills(true, true);
    const start = window.setTimeout(run, 2200);
    const repeat = window.setInterval(run, intervalMs);
    return () => {
      clearTimeout(start);
      clearInterval(repeat);
    };
  }, [enabled, checkSkills]);
  useEffect(() => {
    ++appRequest.current;
    setCheckingApp(false);
    setAppUpdate(undefined);
    setAppError("");
    showOffer(false);
    if (!checkAppUpdates) return;
    const run = () => void checkApp(false);
    const start = window.setTimeout(run, 3500);
    const repeat = window.setInterval(run, intervalMs);
    return () => {
      clearTimeout(start);
      clearInterval(repeat);
    };
  }, [checkAppUpdates, checkApp]);

  const patchVersion = (row: SkillVersion) =>
    setVersions((old) => [row, ...old.filter((x) => x.slug !== row.slug)]);
  return {
    versions,
    checkingSkills,
    checkSkills,
    lastChecked,
    patchVersion,
    appUpdate,
    checkingApp,
    checkApp,
    appError,
    offer,
    showOffer,
  };
}
