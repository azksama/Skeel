import { useEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { Check, Copy, Search, X } from "lucide-react";
import { copyToClipboard, errorMessage, platformLabel } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useWorkspace } from "../lib/workspace";
import { stdioLine } from "../lib/mcpInstructions";
import type { McpTransport } from "../types";

type Options<T extends string> = {
  label: string;
  value: T;
  options: readonly (readonly [T, string])[];
  onChange: (value: T) => void;
  disabled?: boolean;
  variant?: "segments" | "tabs";
};

export function Choices<T extends string>({ label, value, options, onChange, disabled, variant = "segments" }: Options<T>) {
  return (
    <div className={variant} role="group" aria-label={label}>
      {options.map(([id, name]) => (
        <button key={id} type="button" disabled={disabled} aria-pressed={id === value}
          onClick={() => onChange(id)}>{name}</button>
      ))}
    </div>
  );
}

export function Transport({ value, onChange, compact = false, disabled }: {
  value: McpTransport;
  onChange: (transport: McpTransport) => void;
  compact?: boolean;
  disabled?: boolean;
}) {
  const { t } = useI18n();
  return <Choices<McpTransport> label={t("Transport préféré", "Preferred transport")}
    value={value} onChange={onChange} disabled={disabled} options={[
      ["stdio", compact ? "Stdio" : t("Stdio (recommandé)", "Stdio (recommended)")],
      ["http", t("HTTP local", "Local HTTP")],
    ]} />;
}

export function Switch({ label, checked, onChange, description, disabled }: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  description?: ReactNode;
  disabled?: boolean;
}) {
  return (
    <div className="switch-field">
      <button type="button" className="switch-row" role="switch" aria-checked={checked}
        disabled={disabled} onClick={() => onChange(!checked)}>
        {label}<span aria-hidden="true" className="switch-track" />
      </button>
      {description && <p>{description}</p>}
    </div>
  );
}

export function Autostart({ mode = "settings" }: { mode?: "settings" | "welcome" | "compact" }) {
  const { t } = useI18n();
  const { status, toggleAutostart, autostartBusy } = useWorkspace();
  const [error, setError] = useState("");
  const platform = platformLabel(status.platform);
  return (
    <div>
      <Switch disabled={autostartBusy} checked={status.autostartEnabled}
        label={mode === "welcome"
          ? t("Lancer Skeel au démarrage de {platform}", "Start Skeel when {platform} starts",{platform})
          : t("Lancer au démarrage", "Launch at startup")}
        onChange={() => { setError(""); void toggleAutostart().catch((e) => setError(errorMessage(e))); }}
        description={mode === "welcome"
          ? t("Skeel restera disponible dans la zone de notification.", "Skeel will stay available in the system tray.")
          : mode === "settings" && t("Ouvrir Skeel en arrière-plan au démarrage de {platform}.",
            "Run Skeel in the background when {platform} starts.",{platform})}
      />
      {error && <p role="alert">{error}</p>}
    </div>
  );
}

export function CopyButton({ value, label, iconOnly = false, disabled = false }: {
  value: string;
  label?: string;
  iconOnly?: boolean;
  disabled?: boolean;
}) {
  const { t } = useI18n();
  const [state, setState] = useState<"idle" | "ok" | "failed">("idle");
  useEffect(() => {
    if (state === "idle") return;
    const timeout = window.setTimeout(() => setState("idle"), 1800);
    return () => window.clearTimeout(timeout);
  }, [state]);
  const base = label ?? t("Copier", "Copy");
  const text = state === "idle" ? base : state === "ok" ? t("Copié", "Copied") : t("Copie impossible", "Copy failed");
  const Icon = state === "ok" ? Check : state === "failed" ? X : Copy;
  return (
    <button className={iconOnly ? "icon-btn" : "btn"} type="button" title={text} aria-label={text}
      disabled={disabled} onClick={async () => setState(await copyToClipboard(value) ? "ok" : "failed")}>
      <Icon size={16} /><span aria-live="polite" className={iconOnly ? "sr-only" : undefined}>{text}</span>
    </button>
  );
}

export function CopyLine({ value, label, content }: { value: string; label: string; content?: string }) {
  return (
    <div className="copy-line">
      <code title={value}>{content ?? value}</code>
      <CopyButton value={value} label={label} iconOnly />
    </div>
  );
}

export function Connections({ compact = false }: { compact?: boolean }) {
  const { t } = useI18n();
  const { status } = useWorkspace();
  return (
    <div className={compact ? "connections compact" : "connections"}>
      <section>
        <h4>{compact ? "Stdio" : t("Commande Stdio", "Stdio command")}</h4>
        {!compact && <p>{t("Chaque éditeur lance son propre processus Skeel.", "Each editor starts its own Skeel process.")}</p>}
        <CopyLine value={stdioLine(status)} label={t("Copier la commande Stdio", "Copy Stdio command")}
          content={compact ? [status.stdioCommand.split(/[\\/]/).pop(), ...status.stdioArgs].join(" ") : undefined} />
      </section>
      <section>
        <h4>{compact ? t("HTTP local", "Local HTTP") : t("Adresse HTTP locale", "Local HTTP address")}</h4>
        {!compact && <p>{t("Gardez Skeel ouvert pour partager une connexion entre vos éditeurs.",
          "Keep Skeel open to share a connection between editors.")}</p>}
        <CopyLine value={status.httpUrl} label={t("Copier l’adresse HTTP", "Copy HTTP address")} />
      </section>
    </div>
  );
}

export function SearchBox({ value, onChange, placeholder, inputRef, shortcut }: {
  value: string;
  onChange: (text: string) => void;
  placeholder: string;
  inputRef?: Ref<HTMLInputElement>;
  shortcut?: string;
}) {
  const { t } = useI18n();
  return (
    <div className="search-box">
      <Search size={16} />
      <input ref={inputRef} aria-label={placeholder} placeholder={placeholder} value={value}
        onChange={(e) => onChange(e.target.value)} />
      {value ? <button className="icon-btn" type="button" onClick={() => onChange("")}
        aria-label={t("Effacer la recherche", "Clear search")}><X size={15} /></button> : shortcut && <kbd>{shortcut}</kbd>}
    </div>
  );
}

export function Modal({ title, children, onClose, busy, className = "" }: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  busy?: boolean;
  className?: string;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const { t } = useI18n();
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  return (
    <dialog ref={ref} aria-label={title} className={className}
      onCancel={(event) => { event.preventDefault(); if (!busy) onClose(); }}
      onClick={(event) => { if (!busy && event.target === ref.current) onClose(); }}>
      <div className="dialog-content">
        <button type="button" className="icon-btn dialog-close" aria-label={t("Fermer", "Close")}
          disabled={busy} onClick={onClose}><X size={18} /></button>
        {children}
      </div>
    </dialog>
  );
}
