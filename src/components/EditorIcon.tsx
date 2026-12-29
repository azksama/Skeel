import { Folder } from "lucide-react";

const supported = new Set([
  "t3-code",
  "claude-code",
  "claude-desktop",
  "codex",
  "cursor",
  "vscode",
  "opencode",
  "antigravity",
  "windsurf",
  "zed",
  "gemini-cli",
  "cline",
  "roo-code",
  "kiro",
  "trae",
  "amp",
  "continue",
  "copilot-cli",
  "kilo-code",
  "factory",
  "amazon-q",
]);

export default function EditorIcon({ id, size = 20 }: { id: string; size?: number }) {
  return supported.has(id) ? (
    <img className="editor-icon" src={"/editors/" + id + ".svg"} alt="" width={size} height={size} />
  ) : (
    <Folder aria-hidden="true" size={size} />
  );
}
