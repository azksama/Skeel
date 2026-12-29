// Rebuild the offline provenance index from public Git object IDs only.
// No local skill files, authors, user directories or credentials enter this file.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const catalog = JSON.parse(readFileSync(new URL("../src/catalog.json", import.meta.url), "utf8"));
const repos = [...new Set(catalog.map((s) => s.repo))].sort();
const checkoutRoot = process.argv[2];
if (!checkoutRoot)
  throw Error("Usage: node scripts/index-sources.mjs <directory with checkouts named owner_repo>");
const rows = new Map();
const currentPaths = new Set();
for (const repo of repos) {
  if (!/^[a-zA-Z0-9_.-]+\/[a-zA-Z0-9_.-]+$/.test(repo)) throw Error("Invalid source");
  const cwd = join(checkoutRoot, repo.replace("/", "_"));
  const git = (...args) => execFileSync("git", args, { cwd, encoding: "utf8", maxBuffer: 128 << 20 }).trim();
  if (git("remote", "get-url", "origin") !== "https://github.com/" + repo + ".git")
    throw Error("Unexpected origin for " + repo);
  const changes = git(
    "-c",
    "core.quotepath=false",
    "log",
    "--first-parent",
    "--reverse",
    "--diff-merges=first-parent",
    "--pretty=format:%H",
    "--no-abbrev",
    "--no-renames",
    "--raw",
    "HEAD",
  );
  const files = new Map();
  let rev;
  function snapshot() {
    for (const [file, blob] of files) {
      if (file !== "SKILL.md" && !file.endsWith("/SKILL.md")) continue;
      const prefix = file.slice(0, -8);
      const pieces = [...files]
        .filter(([p]) => p.startsWith(prefix))
        .map(([p, oid]) => p.slice(prefix.length) + "\0" + oid + "\n")
        .sort();
      const digest = createHash("sha256").update(pieces.join("")).digest("hex");
      const id = [repo, prefix, digest].join("\t");
      if (!rows.has(id)) rows.set(id, [blob, digest, repo, prefix.slice(0, -1), rev].join("\t"));
    }
  }
  for (const line of changes.split("\n")) {
    if (/^[0-9a-f]{40}$/.test(line)) {
      snapshot();
      rev = line;
      continue;
    }
    if (!line.startsWith(":")) continue;
    const [meta, path] = line.split("\t");
    const [, mode, , sha, action] = meta.split(" ");
    if (action === "D" || !mode.startsWith("100")) files.delete(path);
    else if (
      !/(^|\/)(?:\.git|node_modules|target|__MACOSX|\.skeel-meta\.json|\.skillmode-meta\.json)(?:\/|$)/.test(
        path,
      )
    )
      files.set(path, sha);
  }
  snapshot();
  for (const name of files.keys())
    if (name === "SKILL.md" || name.endsWith("/SKILL.md")) {
      currentPaths.add(repo + "\t" + name.slice(0, -8).replace(/\/$/, ""));
    }
}
// A revision may have been moved intact within a monorepo. Prefer paths still in use.
const index = [...rows.values()].sort();
function active(line) {
  const [, , repo, path] = line.split("\t");
  return currentPaths.has(repo + "\t" + path);
}
index.sort((a, b) => Number(active(b)) - Number(active(a)));
writeFileSync(new URL("../src-tauri/data/sources.tsv", import.meta.url), index.join("\n") + "\n");
console.log(rows.size, "public skill revisions indexed");
