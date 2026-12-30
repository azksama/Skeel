<p align="center">
  <a href="https://skeel.azks.fr/">
    <img src="docs/images/skeel-wordmark-black.svg" alt="Skeel" width="234">
  </a>
</p>

<h1 align="center">All&nbsp;your&nbsp;skills. Fewer&nbsp;tokens.</h1>

<p align="center">
  Install skills once for Claude Code, Codex, Cursor, and <a href="#supported-mcp-clients">18&nbsp;more&nbsp;tools</a>.<br>
  With Skeel, agents search your local library over MCP and read only what they need.
</p>

<p align="center">
  <a href="https://github.com/azksama/Skeel/releases/latest/download/Skeel-win-Setup.exe"><strong>Get&nbsp;for&nbsp;Windows</strong></a>&nbsp;&nbsp;·&nbsp;&nbsp;<a href="https://github.com/azksama/Skeel/releases/latest/download/Skeel-mac-Universal.dmg"><strong>Get&nbsp;for&nbsp;Mac</strong></a>
  &emsp;
  <a href="https://skeel.azks.fr/?lang=en#demo">Try&nbsp;the&nbsp;demo</a>&nbsp;&nbsp;·&nbsp;&nbsp;<a href="#browser-extensions">Chrome&nbsp;&amp;&nbsp;Firefox</a>
</p>

![Skeel Home showing estimated token savings, MCP status, recently added skills, and shortcuts to updates and imports](docs/images/home.png)

<p align="center">
  <sub>20 public skills · 20 demo tasks · <a href="#activity-and-token-estimates">How savings work</a></sub>
</p>

## How it works

In the [interactive demo](https://skeel.azks.fr/?lang=en&skill=frontend-design#demo), your agent needs one skill to design a landing page. It searches for `frontend design` through Skeel’s local [Model Context Protocol (MCP) server](#connect-an-editor) and reads `frontend-design`. The other 19 files stay out of the conversation. If the agent knows the exact identifier, it can skip the search results entirely.

| What the agent loads | Estimated input tokens |
| --- | ---: |
| All 20 `SKILL.md` files | 50,106 |
| Search results and the selected skill | 2,617 |
| Just the skill, by exact identifier | **2,341** |

These estimates cover the skill text and search results. The [discovery benchmark](benchmarks/discovery/README.md) also measures native Codex and full session usage. Actual savings depend on what your editor would otherwise load. [Reproduce the example](#verify-the-demo-and-run-additional-tests).

[Quick start](#quick-start) · [Library](#your-skill-library) · [GitHub](#github-access) · [Editors](#connect-an-editor) · [Activity](#activity-and-token-estimates) · [MCP tools](#mcp-tools) · [Build from source](#development)

## Installation

| Platform | Download | Getting started |
| --- | --- | --- |
| Windows x64 | [Installer](https://github.com/azksama/Skeel/releases/latest/download/Skeel-win-Setup.exe) | Run `Skeel-win-Setup.exe`. The Velopack installer uses WebView2. |
| Windows x64, portable | [Portable ZIP](https://github.com/azksama/Skeel/releases/latest/download/Skeel-win-Portable.zip) | Extract the entire archive and run `Skeel.exe`. Keep the folder in place once you connect an editor. |
| macOS 12 or later | [Universal DMG](https://github.com/azksama/Skeel/releases/latest/download/Skeel-mac-Universal.dmg) | Drag Skeel into Applications. The same app runs on Apple Silicon and Intel. |

The Windows executables are unsigned. The Mac app has an ad hoc signature and no Apple notarization, so macOS may block the first launch. Check your download against [SHA256SUMS.txt](https://github.com/azksama/Skeel/releases/latest/download/SHA256SUMS.txt). [Browse all releases](https://github.com/azksama/Skeel/releases).

<details>
<summary><strong>Verify a download and update Skeel</strong></summary>

On Windows, run this command in PowerShell from your download folder.

```powershell
Get-FileHash .\Skeel-win-Setup.exe -Algorithm SHA256
```

On macOS, run this command in Terminal from your download folder.

```sh
shasum -a 256 Skeel-mac-Universal.dmg
```

The Mac build has no Developer ID signature. On Windows, quit version 0.1.0 from the system tray before running the new installer. The portable and installed versions share the same local library. To register browser links for a portable copy, open **Settings → Integrations**.

Under **Settings → Updates**, choose **Stable** or **Beta**. Beta also includes newer stable releases. After setup, Skeel checks GitHub Releases at startup and every six hours. You can turn off automatic checks or select **Check now**.

- **Windows** checks the update manifest’s Ed25519 signature against the embedded public key. Choose **Install and restart** to download the package, verify its SHA-256 hash, and apply it. Finish any tasks using MCP first. **Later** keeps your current version.
- **macOS** updates are manual. Download the new DMG, quit Skeel, and replace the app in Applications.

</details>

## Quick start

1. **Connect your editor.** Open Skeel, choose your language, and select your editors. Start with **Stdio** so each editor can launch Skeel when needed.
2. **Add a skill.** Import an existing skill during setup or open **Home → Browse catalog** and install `frontend-design` from the [46 curated skills](src/catalog.json).
3. **Try it in your editor.** Restart the editor if needed, then give your agent a task.

> Use Skeel to read the frontend-design skill. Design a landing page for a coffee roaster that ships a different single-origin coffee every month.

Open **Home** and click the token counters to see what the agent loaded. Hover over the status dot next to the window controls, or focus it with the keyboard, to check the HTTP server and port. Click it to open Settings.

<details>
<summary><strong>All five setup steps</strong></summary>

1. **Language** supports English, French, German, Simplified Chinese, Traditional Chinese, Japanese, and Korean.
2. **MCP** lets you select editors and choose Stdio or local HTTP.
3. **Import** shows the detected paths. Review the skills you want to copy. Skeel keeps your originals by default.
4. **Integrations** lets you enable [automatic sync](#automatic-editor-sync), [connect GitHub](#github-access), and [set up browser extensions](#browser-extensions). All three are optional.
5. **Summary** compares loading every imported skill with searching the index and reading the largest imported `SKILL.md` as an example. It counts each imported skill once and leaves your activity counters untouched.

You can skip setup and return to it later with **Settings → Run initial setup again**.

</details>

## Your skill library

Update a skill once and every connected editor gets the new version on its next read. In **My skills**, search by name, description, author, or tag. Each row shows the estimated token count for the main `SKILL.md`. Open a reference to see its own size and token count. Browsing the library in Skeel records no MCP calls.

![My skills with a keyboard accessibility checklist open, token estimates for each skill, and separate tabs for references and scripts](docs/images/library.png)

### Add skills and create collections

- **From your editors.** Open **Home → Import skills**, check the detected folders, select the skills you want, and click **Import**. Review the report for any skipped duplicates.
- **From a file or repository.** Open **My skills → Install** and choose a Markdown file, ZIP archive, local folder, or GitHub URL. If a folder contains several skills, pick individual entries or use **Select all**. With a search active, this selects the visible results. Batch installs preserve existing skills and let you retry individual failures.
- **From the catalog.** Select **Install** to download the complete skill folder at a verified GitHub revision. Skeel does not run scripts during installation. Review the source and instructions before giving an agent access.

Folder installs include nested files such as `references/`, `scripts/`, and `assets/`. A GitHub link to `SKILL.md` includes its containing folder. For a local `SKILL.md`, enable **Include the entire skill folder** to bring along the other files. Skeel skips or rejects symlinks, internal metadata, and directories such as `.git` and `node_modules`. It never follows links outside the skill folder.

Open the selector above the search box to browse **collections**. Skeel groups two or more skills that share a repository, GitHub owner, or declared author (`author`, `creator`, or `metadata.author`). It ignores case and combines identical groups. Author labels help organize skills and do not verify identity.

Use the folder **+** button to create your own collection and the pencil to edit or delete it. A skill can belong to several collections. Deleting a collection keeps its files.

<details>
<summary><strong>Import locations and optional source deletion</strong></summary>

A path starting with `~` is relative to your home directory (`%USERPROFILE%` on Windows). If several editors share a folder, **Select all** imports each physical source once. Separate copies of the same skill remain visible.

| Source | Folders Skeel scans |
| --- | --- |
| Claude Code | `~/.claude/skills` |
| Google Antigravity | `~/.gemini/skills`, `~/.gemini/antigravity/skills`, `~/.gemini/config/skills` |
| Gemini CLI | `~/.gemini/skills` |
| OpenCode | `~/.config/opencode/skills` and `opencode/skills` in the user configuration directory |
| OpenAI Codex | `~/.codex/skills` |
| Cursor | `~/.cursor/skills` |
| Windsurf | `~/.codeium/windsurf/skills` |
| VS Code / Copilot | `~/.copilot/skills` |
| GitHub Copilot CLI | `~/.copilot/skills` or `$COPILOT_HOME/skills` |
| Cline (VS Code) | `~/.cline/skills` |
| Roo Code (VS Code) | `~/.roo/skills` |
| Kilo Code (VS Code) | `~/.kilocode/skills` |
| Kiro | `~/.kiro/skills` |
| Trae | `~/.trae/skills` |
| Amp | `~/.config/agents/skills` |
| Factory Droid | `~/.factory/skills` |
| Agents Standard | `~/.agents/skills` |

**+ Project folder** adds the selected root and its `.agents/skills`, `.claude/skills`, `.cursor/skills`, `.opencode/skills`, `.codex/skills`, and `skills` subfolders. In each location, Skeel lists subfolders containing `SKILL.md` and individual `.md` files other than `README.md`. Review Markdown documents in the project root carefully.

Leave **Delete sources after verifying copies** off to keep your originals. When enabled, Skeel checks that the installed `SKILL.md` is readable and nonempty. For folders, it also compares the presence and byte size of every file selected for copying, including nested files. It keeps the source on any mismatch. If the source is a symlink or junction, both the link and its target stay in place.

> **Deleting a source folder also removes files excluded from the copy.** These include `.git`, `node_modules`, `target`, `__MACOSX`, `.skeel-meta.json`, `.skillmode-meta.json`, and links inside the folder.

</details>

<details>
<summary><strong>Storage and migration from SkillMode</strong></summary>

Each skill lives in `~/.skeel/skills/<slug>/` with its `SKILL.md`, references, and scripts. The **slug** is the identifier returned by `search`. Settings live in `~/.skeel/settings.json`.

Skeel checks `SKEEL_HOME` first, then `SKILLMODE_HOME`, and defaults to `~/.skeel`. The old `~/.skillmode` folder stays intact. To reuse it, set `SKEEL_HOME` to its absolute path for both the desktop app and any editors that launch Stdio. You can also import copies of the old skills into the new library. Skeel reads `.skillmode-meta.json` and writes new metadata to `.skeel-meta.json`.

</details>

<details>
<summary><strong>How local tagging works</strong></summary>

A small local classifier supplements the author’s tags. At build time, it learns 71 categories from [training examples](src-tauri/data/training.tsv) and [key phrases](src-tauri/data/topics.tsv) using TF-IDF vectors and class centroids. It gives more weight to titles, descriptions, and distinctive phrases. It can skip a prediction when there’s too little evidence. Classification runs on your machine and leaves the original files untouched.

On the [internal set of 46 skills](scripts/check-tags.mjs), 78 of 85 suggested tags matched the reference labels, up from 63 of 102 in 0.3.0. The same set helped tune the classifier. Accuracy on other libraries remains unmeasured.

</details>

### Automatic editor sync

**Settings → Integrations → Sync editor skills** is off by default. Once you enable and confirm it, Skeel scans the standard editor folders every 30 seconds while the app is running, even when minimized. This covers existing and future skills, including those you skipped during manual import. It excludes project folders added by hand.

After two identical scans, Skeel imports new skills without overwriting existing ones. **It moves each fully verified original out of the editor**, including identical duplicates, to `~/.skeel/backups/harnesses/sync-…/original/`. The adjacent `source.json` records the old path. To restore an original, disable sync and move the backup to that path.

Conflicts, links, Skeel guides, system components, folders containing excluded items, and sources that cannot be moved stay in place. **Home → Local copies** lets you compare identical copies, changed files, and unrelated skills with the same name. You can copy paths from this view without deleting anything.

### Skill updates

Open **Home → Updates** to review each skill’s source, revision, and available changes.

| Action | What happens |
| --- | --- |
| **Check now** | Compares the skill’s files with GitHub. Changes elsewhere in the repository do not trigger an update. |
| **Update** | Installs the proposed revision and backs up the current version in `~/.skeel/backups/<slug>/`. |
| **Update all** | Opens a review of available updates. Select individual skills or use a filter to limit the batch to visible results. If a revision or local copy changes during review, Skeel skips it and continues. |
| **Automatic updates** | Opt in per skill for authors you trust. Periodic checks work independently of this setting. Local edits pause updates. |
| **Restore** | Recovers the previous copy and pauses automatic updates. |

Skeel recognizes GitHub links, Git metadata, lockfiles, and declarations in `SKILL.md`. It also compares files against a [local index](src-tauri/data/sources.tsv) of 2,616 historical versions across ten public repositories. Partial matches require confirmation. A name alone never authorizes an update.

For an unknown or moved source, select **Link** or **Source** and provide the exact GitHub folder. If the remote folder disappears, Skeel keeps your local copy. Private repositories require a [connected account](#github-access) with continued read access.

## GitHub access

Under **Settings → Integrations → Connect GitHub**, use an existing GitHub CLI session or a fine-grained personal access token. Skeel displays the remaining quota and reset time. The [standard GitHub REST API limit](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) increases from 60 requests per hour per IP address to 5,000 per hour per authenticated user. Other GitHub limits still apply.

For a **private repository**, give the token access to that repository with **Contents → Read-only**. Your organization may require approval. Paste the GitHub folder URL into **My skills → Install**, then review the selection. Skeel retrieves and verifies the selected files through GitHub’s API.

> Agents cannot use your GitHub credentials through MCP to install private skills. Once you install a private skill in the app, connected agents can read it.

<details>
<summary><strong>Find GitHub CLI and manage credentials</strong></summary>

Check your GitHub CLI session with `gh auth status --hostname github.com`. If needed, sign in with `gh auth login --hostname github.com`.

On Windows, run `(Get-Command gh).Source` in PowerShell to find the executable. Skeel checks standard GitHub CLI, WinGet, Scoop, and Chocolatey locations as well as registered application paths. It ignores arbitrary executables in the working directory to avoid running a program bundled with a skill. Select **Find GitHub CLI** to scan again. For a custom location outside these paths, use a fine-grained token.

Windows Credential Manager stores the CLI account name or personal token separately for each library. On other platforms, the connection lasts for the session. Skeel sends the token only to `https://api.github.com` and disables automatic redirects. For a renamed repository, it accepts only a numeric repository reference on the same API, verifies the name, and records the new name during the update. Public CDN downloads are anonymous.

**Disconnect** removes the association in Skeel and keeps your GitHub CLI session. Revoke personal tokens in your GitHub account settings.

</details>

<a name="extensions-chrome-et-firefox"></a>

## Browser extensions

Add a skill from a GitHub repository or a directory such as [skills.sh](https://www.skills.sh/vercel-labs/skills/find-skills). The **Add to Skeel** button follows your browser’s language and appears above **Installs** on skills.sh.

1. Open **Settings → Integrations** and check the `skeel://` link handler. Skeel detects registered Windows browsers and common installations on Windows and macOS.
2. Select **Install** beside a browser or use **Browser not detected** to pick its family. Skeel prepares the files in `~/.skeel/browser-extensions/`. You can also download and extract one of the ZIPs below.
3. Finish loading the extension in your browser. If the browser blocks a link to an internal page, paste the address into its address bar.

| Browser | Manual installation |
| --- | --- |
| [Chrome, Edge, Brave, Helium, and other Chromium browsers](https://github.com/azksama/Skeel/releases/latest/download/Skeel-Chrome.zip) | Open the extensions page, such as `chrome://extensions`. Turn on **Developer mode**, choose **Load unpacked**, and select the extracted folder. Keep it in place. |
| [Firefox, Zen, and other Firefox browsers](https://github.com/azksama/Skeel/releases/latest/download/Skeel-Firefox.zip) | Open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and select `manifest.json`. The unsigned extension must be [reloaded after each restart](https://extensionworkshop.com/documentation/develop/temporary-installation-in-firefox/). |

Open a [GitHub skill repository](https://github.com/anthropics/skills) or a skill page, choose **Add to Skeel** or **Review in Skeel**, and allow the browser to open the app. For a repository, click **View skills**. Check the source and folder before confirming the installation.

<details>
<summary><strong>Supported directories and extension permissions</strong></summary>

The extensions also recognize skill pages on [Awesome GitHub Copilot](https://awesome-copilot.github.com/skills/), [SkillsMP](https://skillsmp.com/skills), [LobeHub](https://lobehub.com/skills), [Skills Directory](https://www.skillsdirectory.com/), [SkillHub](https://www.skillhub.club/skills), [SkillsLLM](https://skillsllm.com/), [SkillsKit](https://www.skillskit.dev/), and [Skills.rest](https://skills.rest/).

The extension builds a GitHub link from an identifiable source. It never executes page commands, accesses cookies or MCP, or downloads files. A directory listing does not guarantee that a skill is trustworthy. If the source is unclear, paste the exact GitHub folder URL into **My skills → Install**. The ZIPs are distributed outside browser stores.

</details>

## Connect an editor

Open **Editors**, choose the transport, and select **Install** beside one client or **Install on detected editors**. Restart open clients as needed. Check that the `skeel` server exposes the [MCP tools](#mcp-tools) allowed by its access mode.

![Skeel detecting eight editors and showing five connected over Stdio, with installation instructions on the left](docs/images/editors.png)

| Transport | How it works |
| --- | --- |
| **Stdio** (recommended) | The editor starts Skeel with `--mcp-stdio` and exchanges one JSON-RPC message per line. The desktop app can stay closed. |
| **Local HTTP** | The desktop app serves `POST http://127.0.0.1:4123/mcp` by default. Check the server with `GET /health`. Reinstall the affected client configurations after changing the port. |

> [!IMPORTANT]
> The desktop app starts the HTTP server even when you prefer Stdio. It listens on `127.0.0.1` and accepts local clients without a token by default. **Settings → MCP server → Read-only HTTP** limits access to `search`, `resolve` and `read`. For separate client permissions, see [access controls](docs/discovery.md#access-controls). To use Stdio alone, choose **Quit** from the tray or menu bar. Closing the window only hides it.

Skeel installs a [short English guide](src-tauri/data/guide.md) in `skeel/SKILL.md` under the first supported skills folder. T3 Code uses the shared `~/.agents/skills` directory. Skeel also sends a short hint during MCP initialization. [Codex gets `resolve` at startup and a `read` hint with unbudgeted choices over Stdio](docs/discovery.md#codex-tool-calls). The optional project guide adds up to four preferred IDs. Use **Settings → Updates → Install guide** to add missing guides or refresh older Skeel-managed copies. Skeel preserves personal files and keeps a shared guide while another connected client uses it.

<details>
<summary><strong>Let an agent configure the connection</strong></summary>

1. In **Editors**, choose **Stdio** or **Local HTTP**. Under **Instructions for your AI agent**, click **Copy prompt**.
2. Paste the prompt into the client you want to configure on the same machine. It includes the current executable, arguments, and port. The **T3 Code** tab prepares a `t3_mcp_server_update` call. The **JSON / CLI** tab lets you copy standard JSON or the [Claude Code command](https://code.claude.com/docs/en/mcp) `claude mcp add`.
3. Reconnect and check for `resolve`, `search` and `read` via `tools/list`. Use `ping` when available. If the client only exposes tool calls, try `search` with `{"limit":1,"budget":24}`. An empty list is valid. An unrestricted blank search would expose the whole catalog.

</details>

<details>
<summary><strong>Configuration backups, startup, and HTTP behavior</strong></summary>

Before changing an existing configuration, Skeel saves a sibling file with the suffix `.skeel.bak`. It writes and syncs a temporary file before replacing the original. Each subsequent change replaces the backup. **Reinstall** migrates a detected `skillmode` entry to `skeel`. **Uninstall** removes both entries and keeps your library.

On Windows, macOS, and Linux, **Launch at startup** starts Skeel in the background at sign-in with `--hidden`. Use the tray or menu bar icon to **Open Skeel** or **Quit**.

If a new HTTP port is busy, the old one stays active. Skeel does not serve an SSE stream, so `GET /mcp` returns `405` with `Allow: POST`. Both `/mcp` and `/health` accept clients without an `Origin` header. When the header is present, only permitted local origins (localhost, loopback, and Tauri, with an optional port) are accepted. Other origins receive `403 Forbidden`. See the [MCP HTTP transport specification](https://modelcontextprotocol.io/specification/2025-03-26/basic/transports#streamable-http).

</details>

### Supported MCP clients

| Where you work | Supported clients |
| --- | --- |
| Editors | Cursor, Google Antigravity, Kiro, Trae, VS Code / Copilot, Windsurf, Zed |
| Extensions | Cline, Continue, Kilo Code, Roo Code |
| Agents and desktop apps | Amp, Amazon Q CLI, Claude Code, Claude Desktop, Codex, Factory Droid, Gemini CLI, GitHub Copilot CLI, OpenCode, T3 Code |

<details>
<summary><strong>Configuration paths for all 21 clients</strong></summary>

T3 Code, Claude Desktop, Zed, Continue, and Amazon Q CLI use MCP without a dedicated import directory. Agents Standard and project folders are import sources only.

`<config>` is the operating system’s user configuration folder, usually `%APPDATA%` on Windows, `~/Library/Application Support` on macOS, or `$XDG_CONFIG_HOME` on Linux (default `~/.config`). For VS Code extensions, `<extensions>` means `<config>/Code/User/globalStorage`.

| Client | Configuration file | Key or format |
| --- | --- | --- |
| Claude Code | `~/.claude.json` | `mcpServers` |
| T3 Code | `~/.t3/userdata/settings.json` | `mcpServers.skeel` with `enabled` and `transport.type` |
| Claude Desktop | `<config>/Claude/claude_desktop_config.json` | `mcpServers` |
| Google Antigravity | `~/.gemini/config/mcp_config.json` or `~/.gemini/antigravity/mcp_config.json` | `mcpServers` |
| OpenCode | `~/.config/opencode/opencode.json` or `<config>/opencode/opencode.json` | `mcp`, type `local` or `remote` |
| OpenAI Codex | `~/.codex/config.toml` | TOML table `[mcp_servers.skeel]` |
| Cursor | `~/.cursor/mcp.json` | `mcpServers` |
| Windsurf | `~/.codeium/windsurf/mcp_config.json` | `mcpServers`, `serverUrl` for HTTP |
| VS Code / Copilot | `<config>/Code/User/mcp.json` | `servers`, type `stdio` or `http` |
| [Zed](https://zed.dev/docs/ai/mcp) | `<config>/Zed/settings.json` on Windows, `~/.config/zed/settings.json` on macOS and Linux | `context_servers`, preserves JSONC comments |
| [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/) | `~/.gemini/settings.json` | `mcpServers`, `httpUrl` for HTTP |
| [GitHub Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers) | `~/.copilot/mcp-config.json` or `$COPILOT_HOME/mcp-config.json` | `mcpServers` |
| Cline (VS Code) | `<extensions>/saoudrizwan.claude-dev/settings/cline_mcp_settings.json` | `mcpServers` |
| Roo Code (VS Code) | `<extensions>/rooveterinaryinc.roo-cline/settings/mcp_settings.json` | `mcpServers` |
| Kilo Code (VS Code) | `<extensions>/kilocode.kilo-code/settings/mcp_settings.json` | `mcpServers` |
| Kiro | `~/.kiro/settings/mcp.json` | `mcpServers` |
| Trae | `~/.trae/mcp.json`, falling back to `<config>/Trae/User/mcp.json` if it exists | `mcpServers` |
| Amp | `~/.config/amp/settings.json` | Literal key `"amp.mcpServers"` |
| [Continue](https://docs.continue.dev/customize/deep-dives/mcp) | `~/.continue/mcpServers/skeel.json` | `mcpServers`, leaves `config.yaml` untouched |
| Factory Droid | `~/.factory/mcp.json` | `mcpServers` |
| Amazon Q CLI | `~/.aws/amazonq/mcp.json` | `mcpServers` |

</details>

## Activity and token estimates

Click the counters on **Home** to compare **Without Skeel** (loading every `SKILL.md`) with **With Skeel** (the text returned by MCP). Switch between tokens and USD over 7, 30, or 90 days, including today. Hover over the chart or use the arrow keys to explore a day. Group the table by model, day, or MCP tool.

![Activity comparing the estimated input cost of loading every skill with the cost of search and read responses, with a seven-day chart and a breakdown by model](docs/images/activity.png)

*The Home and Activity screenshots use the [public demo](site/skills.js) data for 20 searches, each followed by one read. Dates and model assignments are illustrative. Dollar amounts are estimates.*

**The skill you read counts toward usage.** In the landing page example, the library contains an estimated 50,106 tokens. The search results cost 276 tokens and the selected file costs 2,341. That leaves **47,489 tokens saved** against the full-library baseline. An exact lookup also skips the 276 tokens of search results.

<details>
<summary><strong>How Skeel counts tokens and groups calls</strong></summary>

The local `local_chars_div_4` estimate divides the Unicode character count by four and rounds up. Your model’s tokenizer and actual bill may differ.

- A search or a resolution batch and its follow-up reads share one full-library baseline. Confirmed reuse alone earns no new baseline. Each response, including partial reads, reduces the savings credited to the search, down to zero. The table counts each tool’s usage separately.
- Grouping lasts up to five minutes within a session, project, local day and recognized model. Other editors can write counters without breaking the sequence. HTTP clients should return the `Mcp-Session-Id` header from initialization. To separate parallel tasks, send a distinct `skeel.azks.fr/discovery` value in `params._meta` on each task's calls. See [grouping and limitations](docs/discovery.md#accounting).
- A standalone main-document `read` or `execute` gets its own baseline. A reference or continuation alone earns no savings. Errors, `install`, and `uninstall` contribute no savings. Average savings per call divide the period’s savings by the total number of calls.
- Before 0.3.1, each read could count another full library load. Skeel flags these historical totals because they may overstate savings. The original call order was never recorded. Daily tracking begins with the first call after upgrading.

The Stdio and HTTP servers share `~/.skeel/metrics.json`. All six tools increment their counters even on errors. Skeel uses an interprocess lock and atomic file replacement. It stores totals, the last activity timestamp, and 90 days of daily counts per tool. It does not store queries or response text in the metrics file.

Resetting **Activity** clears totals and daily history, keeps your skills, and recalculates the current library size.

</details>

<details>
<summary><strong>Model detection and API pricing</strong></summary>

Select **Estimated API savings** in Activity to inspect the breakdown, change the reference model, or enter a custom price in USD per million input tokens. Skeel multiplies each model’s tokens by its rate per million and sums the charges for each column. It calculates savings before rounding. Only Skeel’s responses are included. The rest of the conversation is outside the estimate.

The [MCP specification](https://modelcontextprotocol.io/specification/2025-11-25/schema#calltoolrequestparams) does not require the client to identify its model. A client can supply `params._meta["skeel.azks.fr/model"]`, `params._meta.model`, or `params._meta.modelId` on each `tools/call`. A dedicated Stdio process can also set `SKEEL_MODEL`.

Skeel tracks recognized models separately. Calls without a recognized model and older totals use a configurable reference, initially **GPT-6.3 Astra**. Changing the reference recalculates only that portion.

The [local price table](src/api-pricing.json) uses standard short-context text input prices recorded on December 29, 2026 from [OpenAI](https://developers.openai.com/api/docs/pricing/), [Anthropic](https://platform.claude.com/docs/en/about-claude/pricing), and [Google](https://aistudio.google.com/docs/pricing). It excludes long-context and regional rates, caching, batching, subscriptions, and discounts. Skeel calculates these estimates locally without accessing a billing account.

</details>

## Discovery

The current source builds a local SQLite FTS5 index on first use. Unique exact names go straight to the original document. Other queries combine BM25, multilingual topic embeddings, spelling and optional project preferences. The index is private local data. It includes searchable text and can be rebuilt from the skill folders.

Use `resolve` for one or more needs in a single call. Skeel returns each selected document once and asks you to choose when the result is uncertain. To try it locally, open **Playground → resolve** and enter one request per line. You can enable automatic resolution and a compact Codex guide independently under **Settings → MCP server → Search profiles**. Both default to off.

[Compare with native Codex](benchmarks/discovery/RESOLUTION.md) · [Configure projects, budgets, and permissions](docs/discovery.md) · [Reproduce the Windows benchmark](benchmarks/discovery/README.md)

## MCP tools

Pass named arguments in `params.arguments` of `tools/call`. Use the skill’s slug for `skill`. Arguments are strings unless noted otherwise.

| Tool | Required | Optional | Behavior |
| --- | --- | --- | --- |
| `resolve` | `query` or `queries` (1–8 strings) | `auto` (boolean), `budget` (integer), `project` | Returns full matches, shortlists or a miss. Multiple requests share an ordered manifest and one text block per unique file. [Protocol and optional context reuse](docs/discovery.md#resolve). |
| `search` | None | `query` (default `""`), `limit` (integer ≥ 1), `tag`, `detail` (boolean), `budget` (integer), `auto` (boolean), `project` | A unique exact slug or name returns the full `SKILL.md` text. Other queries return up to five compact matches by default. An empty query lists the index. Use `limit`, `tag`, or `detail: true` to force a list. Detailed results include full metadata. |
| `read` | `skill` | `path` (relative, default `SKILL.md`), `offset` (integer ≥ 0), `length` (integer ≥ 1), `project` | Returns a file or a range of Unicode characters. The file size limit is 2 MiB. A missing slug returns an error with up to three similar identifiers in `suggestions`. |
| `execute` | `code` | `skill`, `timeout_ms` (alias `timeoutMs`, integer ≥ 1) | Evaluates JavaScript. The default timeout is 5,000 ms, clamped to 100–30,000 ms. |
| `install` | `source` | `name`, `overwrite` (boolean, default `false`) | Accepts a local path, direct HTTP(S) URL, or GitHub repository, folder (`tree`), or file (`blob`) link. An optional name determines the slug. |
| `uninstall` | `skill` | None | Deletes the shared skill from the central library for all clients. |

Check `result.isError` before processing `result.content`. A successful `read` or unique exact `search` returns plain text. For `resolve`, preserve every text block. Older servers without `resolve` still accept `search` and `read`.

If you know the slug, call `read` directly. If a name is ambiguous, choose a slug from the results. Approximate matches are suggestions by default. Opt in with `auto: true` to allow a single strong match with independent lexical evidence. `budget` only limits compact candidate lists. Selected instructions always arrive in full unless you explicitly request a range. Skeel never substitutes another file for a missing skill, invalid path, or missing reference.

### Try a batch in Playground

**Playground** runs the six tools against your actual library. Choose **execute**, paste the script below, and press **Ctrl+Enter** or **⌘+Enter**. It previews up to three PDF-related skills and returns `[]` when there are no matches.

```js
const matches = skills.search("pdf", 3);
console.log("Matches", matches.length);
matches.map(({ slug }) => ({
  slug,
  preview: skills.read(slug).slice(0, 180),
  files: skills.listFiles(slug)
}));
```

Inside `execute`, `skills.search(query, limit, tag)` always returns a list. Use `skills.list()` for slugs. The global `SKILL` holds the slug passed to `execute` or `null`. The `boa_engine` sandbox evaluates code synchronously and returns the last expression as `result` alongside `ok`, `logs`, `durationMs`, and `error`. Use the dedicated MCP tools for installation and removal.

> [!WARNING]
> `skills.runScript(slug, path, args)` runs a file from `scripts/` in a system process with your user permissions. Use it only with trusted clients and scripts you have reviewed.

## Development

Install Node.js with npm, Rust with Cargo, and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. You’ll need Microsoft C++ tools and WebView2 on Windows, Xcode Command Line Tools on macOS, or WebKitGTK and AppIndicator libraries on Linux.

Run these commands from the repository root in PowerShell or a macOS or Linux terminal.

```sh
# Install dependencies and start the desktop app
npm install
npm run tauri dev

# Check Rust, TypeScript, translations, and the bundled UI
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run build
npx playwright install chromium
npm run test:ui

# Build packages for the current platform
npm run tauri build
```

Packages go to `src-tauri/target/release/bundle/` by default. Running `npm run dev` alone serves a Vite preview on port 1420 with sample data. Use Tauri to test the local library and Boa runtime.

<details>
<summary><strong>Build the universal macOS disk image</strong></summary>

On a Mac, install both Rust targets and run the packaging script.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm ci
bash scripts/pack-macos.sh
```

The [macOS workflow](.github/workflows/macos.yml) builds the app and checks both architectures, the ad hoc signature, MCP calls, and the DMG in `dist-macos/`.

</details>

<details>
<summary><strong>Build the Windows installer and browser extensions</strong></summary>

Use Windows PowerShell 5.1 or later with `vpk` on your PATH or the .NET 8 runtime installed. If `vpk` is missing, the script downloads the latest stable version from NuGet and caches it in `.tools/vpk/`.

```powershell
npm run pack:velopack
npm run pack:extensions
npm run test:desktop
```

The Velopack script uses the project version, the [520 × 300 installer artwork](design/skeel-splash.png), and the Windows icon. Outputs go to `dist-velopack/<version>/releases/` and `dist-extensions/`. The `--mcp-stdio` and `mcp` modes start the server before Velopack and Tauri.

For official releases, `npm run pack:velopack -- -SignFeed` requires the maintainer’s DPAPI-protected private key kept outside the repository. Publish the full package, manifest, and signature under the matching tag, such as `v0.3.1` for `releases.win.json`. Versions matching `X.Y.Z-beta.N` use `releases.win-beta.json` and a GitHub prerelease.

The public key is in [update-key.hex](src-tauri/data/update-key.hex). Verify the signature and packages without the private key using `.\scripts\sign-update.ps1 -Feed <path> -VerifyOnly`.

</details>

### Verify the demo and run additional tests

After building the Windows binary, run `npm run test:site`. It downloads the [20 pinned public files](site/skills.js) into a temporary directory, repeats the searches and reads over Stdio, and checks that each exact lookup returns the same text as `read`.

<details>
<summary><strong>Test commands and source index maintenance</strong></summary>

- **Tagging.** `node scripts/check-tags.mjs` checks the local classifier against 46 pinned skills.
- **Website.** `node scripts/test-site-ui.mjs` checks seven languages across four browser profiles in Chromium.
- **Windows desktop.** `npm run test:desktop` launches the binary with a temporary profile, an isolated library, and available ports. Batch updates also run in a temporary library. Set `SKEEL_LIVE_GITHUB=1` to download public skills. Set `SKEEL_TEST_CLI=1` to test an existing GitHub CLI account and remove the test association afterward. If Skeel is already running, use a test build with a separate Tauri identifier.
- **Extensions.** `npm run test:extensions` uses both folders generated by `npm run pack:extensions`. Install browsers with `npx playwright install chromium firefox` and set `SKEEL_WEB_EXT` to the path of the `web-ext` 10 module. Set `SKEEL_LIVE_GITHUB=1` for live GitHub pages and `SKEEL_LIVE_DIRECTORIES=1` to test available directory listings.
- **Source index.** Clone each repository listed in [the catalog](src/catalog.json) with `--no-checkout` into a common directory. Name each clone `owner_repo` and keep its HTTPS origin ending in `.git`. Run `node scripts/index-sources.mjs <directory>` to regenerate the fingerprints.

</details>

The [website](site/index.html) is a separate static site. The [desktop design notes](design/skeel-interfaces.md) and [website design notes](site/DESIGN.md) document the Argos Design mockups. The app, tray icon, and Windows installer use [logo concept 5](design/skeel-interfaces.md#identité).
