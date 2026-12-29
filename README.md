# Skeel

Skeel réunit une application de bureau **Rust / Tauri v2** et un serveur **MCP « Code Mode »**. Vos éditeurs partagent une bibliothèque locale d’Agent Skills. Un agent peut chercher des skills, lire leurs instructions et combiner plusieurs résultats en un seul appel JavaScript.

## Premier démarrage en quatre étapes

1. **Langue** — Choisissez le français, proposé par défaut, ou l’anglais.
2. **Connexion MCP** — Sélectionnez les éditeurs à connecter parmi les [21 clients pris en charge](#les-21-clients-mcp) et choisissez Stdio ou HTTP local.
3. **Import** — Vérifiez les chemins et sélectionnez les skills à copier. Skeel conserve les originaux par défaut.
4. **Bilan** — Comparez le coût estimé de tous les skills importés à celui d’une recherche suivie de la lecture du seul exemple indiqué. Ouvrez ensuite la bibliothèque.

Vous pouvez passer la configuration et la relancer depuis les réglages. L’icône du bureau, les trois lames blanches de la zone de notification et l’écran d’installation Windows utilisent le [Logo 5 d’Argos Design](design/skeel-interfaces.md#identité).

## Bibliothèque et passage depuis SkillMode

Chaque skill occupe un dossier `~/.skeel/skills/<slug>/` avec un fichier `SKILL.md` et, éventuellement, des références et des scripts. Le **slug** est l’identifiant renvoyé par `search`. Les réglages sont dans `~/.skeel/settings.json`.

Skeel choisit le premier dossier configuré par `SKEEL_HOME`, puis `SKILLMODE_HOME`, puis utilise `~/.skeel`. L’ancien dossier `~/.skillmode` reste intact. Pour le réutiliser, donnez son chemin absolu à `SKEEL_HOME` pour l’application **et** les éditeurs qui lancent Stdio. Vous pouvez aussi importer une copie des anciens skills dans la nouvelle bibliothèque. Skeel lit les métadonnées `.skillmode-meta.json` et écrit les nouvelles dans `.skeel-meta.json`.

## Importer ses skills

1. Ouvrez **Importer** et vérifiez les chemins détectés. Laissez **Supprimer les sources après copie vérifiée** désactivé pour conserver les originaux.
2. Sélectionnez les skills à copier, cliquez sur **Importer** et consultez le rapport. Les doublons sont ignorés par défaut.
3. Ouvrez **Mes skills** pour lire les fichiers copiés. Pour un ajout individuel, cliquez sur **Installer** et indiquez un fichier Markdown, une archive ZIP, un dossier ou une URL.

> **La suppression est facultative.** Skeel vérifie que le `SKILL.md` installé est lisible et non vide. Avant de supprimer un dossier source, il vérifie aussi la présence et la taille en octets de chaque fichier à copier, sous-dossiers compris. En cas d’écart, il conserve la source. Si la source est un lien symbolique ou une jonction, le lien et sa cible sont conservés.
>
> La suppression d’un dossier ordinaire inclut les éléments exclus de la copie, dont `.git`, `node_modules`, `target`, `__MACOSX`, `.skeel-meta.json`, `.skillmode-meta.json` et les liens internes.

Les chemins commençant par `~` partent du dossier personnel, soit `%USERPROFILE%` sous Windows. Si plusieurs outils partagent un dossier, **Tout sélectionner** n’importe chaque source physique qu’une fois. Deux copies distinctes du même skill restent visibles.

| Source | Dossiers examinés |
| --- | --- |
| Claude Code | `~/.claude/skills` |
| Google Antigravity | `~/.gemini/skills`, `~/.gemini/antigravity/skills`, `~/.gemini/config/skills` |
| Gemini CLI | `~/.gemini/skills` |
| OpenCode | `~/.config/opencode/skills` et `opencode/skills` dans le dossier de configuration système de l’utilisateur |
| OpenAI Codex | `~/.codex/skills` |
| Cursor | `~/.cursor/skills` |
| Windsurf | `~/.codeium/windsurf/skills` |
| VS Code / Copilot | `~/.copilot/skills` |
| GitHub Copilot CLI | `~/.copilot/skills` ou `$COPILOT_HOME/skills` |
| Cline (VS Code) | `~/.cline/skills` |
| Roo Code (VS Code) | `~/.roo/skills` |
| Kilo Code (VS Code) | `~/.kilocode/skills` |
| Kiro | `~/.kiro/skills` |
| Trae | `~/.trae/skills` |
| Amp | `~/.config/agents/skills` |
| Factory Droid | `~/.factory/skills` |
| Agents Standard | `~/.agents/skills` |

**+ Dossier projet** ajoute la racine choisie et ses sous-dossiers `.agents/skills`, `.claude/skills`, `.cursor/skills`, `.opencode/skills`, `.codex/skills` et `skills`. Dans chaque emplacement, Skeel propose les sous-dossiers contenant `SKILL.md` et les fichiers `.md` directs, sauf `README.md`. Vérifiez notamment les documents à la racine du projet.

## Connecter un éditeur

Dans **Éditeurs**, choisissez le transport, puis cliquez sur **Installer** pour un éditeur ou sur **Installer sur les éditeurs détectés**. Relancez le client si nécessaire et vérifiez que le serveur `skeel` expose les cinq outils.

- **Stdio (recommandé)** — L’éditeur lance l’exécutable Skeel avec l’argument `--mcp-stdio`. L’application graphique peut rester fermée. Chaque ligne sur les flux standard contient un message JSON-RPC.
- **HTTP local** — Envoyez les appels `POST` à `http://127.0.0.1:4123/mcp` par défaut. Vérifiez l’état avec `GET /health`. Sans flux SSE, `GET /mcp` renvoie `405` avec `Allow: POST`. Si le nouveau port est occupé, l’ancien reste actif. Après un changement de port, réinstallez la configuration HTTP des clients concernés.

Sur `/mcp` et `/health`, les clients sans en-tête `Origin` sont acceptés. Si cet en-tête est présent, seules les origines locales autorisées (localhost, boucle locale et Tauri, avec port facultatif) sont admises. Les autres reçoivent `403 Forbidden`. Voir le [transport HTTP MCP du 26 mars 2025](https://modelcontextprotocol.io/specification/2025-03-26/basic/transports#streamable-http).

Avant de modifier une configuration existante, Skeel enregistre une copie voisine avec le suffixe `.skeel.bak`. Il écrit et synchronise la nouvelle configuration dans un fichier temporaire avant de remplacer l’original. Une nouvelle modification remplace la sauvegarde. Pour migrer une entrée `skillmode` détectée, choisissez **Réinstaller**. Skeel la remplace par `skeel`. **Désinstaller** retire les deux noms et conserve la bibliothèque.

### Confier l’installation à un agent IA

1. Dans **Éditeurs**, sélectionnez **Stdio** ou **HTTP local**. Ouvrez **Instructions pour votre agent IA** et cliquez sur **Copier le prompt**.
2. Collez le texte dans l’agent du client à configurer, sur la même machine. Le prompt reprend la commande, les arguments et le port actuels. L’onglet **T3 Code** prépare un appel à `t3_mcp_server_update`. **JSON / CLI** permet de copier séparément le bloc JSON standard et la [commande Claude Code](https://code.claude.com/docs/en/mcp) `claude mcp add`.
3. Après reconnexion, vérifiez que `tools/list` annonce `search`, `read`, `execute`, `install` et `uninstall`. Un appel `search("")` teste la connexion sans modifier la bibliothèque. Une liste vide est valide.

### Les 21 clients MCP

`<config>` désigne le dossier de configuration utilisateur fourni par le système, généralement `%APPDATA%` sous Windows, `~/Library/Application Support` sous macOS ou `$XDG_CONFIG_HOME` (par défaut `~/.config`) sous Linux. Pour les extensions VS Code, `<extensions>` correspond à `<config>/Code/User/globalStorage`.

| Client | Fichier de configuration | Clé ou format |
| --- | --- | --- |
| Claude Code | `~/.claude.json` | `mcpServers` |
| T3 Code | `~/.t3/userdata/settings.json` | `mcpServers.skeel` avec `enabled` et `transport.type` |
| Claude Desktop | `<config>/Claude/claude_desktop_config.json` | `mcpServers` |
| Google Antigravity | `~/.gemini/config/mcp_config.json` ou `~/.gemini/antigravity/mcp_config.json` | `mcpServers` |
| OpenCode | `~/.config/opencode/opencode.json` ou `<config>/opencode/opencode.json` | `mcp`, type `local` ou `remote` |
| OpenAI Codex | `~/.codex/config.toml` | TOML, table `[mcp_servers.skeel]` |
| Cursor | `~/.cursor/mcp.json` | `mcpServers` |
| Windsurf | `~/.codeium/windsurf/mcp_config.json` | `mcpServers`, champ `serverUrl` en HTTP |
| VS Code / Copilot | `<config>/Code/User/mcp.json` | `servers`, type `stdio` ou `http` |
| [Zed](https://zed.dev/docs/ai/mcp) | `<config>/Zed/settings.json` sous Windows, `~/.config/zed/settings.json` sous macOS et Linux | `context_servers`, commentaires JSONC conservés |
| [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/) | `~/.gemini/settings.json` | `mcpServers`, champ `httpUrl` en HTTP |
| [GitHub Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers) | `~/.copilot/mcp-config.json` ou `$COPILOT_HOME/mcp-config.json` | `mcpServers` |
| Cline (VS Code) | `<extensions>/saoudrizwan.claude-dev/settings/cline_mcp_settings.json` | `mcpServers` |
| Roo Code (VS Code) | `<extensions>/rooveterinaryinc.roo-cline/settings/mcp_settings.json` | `mcpServers` |
| Kilo Code (VS Code) | `<extensions>/kilocode.kilo-code/settings/mcp_settings.json` | `mcpServers` |
| Kiro | `~/.kiro/settings/mcp.json` | `mcpServers` |
| Trae | `~/.trae/mcp.json` ou, en son absence, `<config>/Trae/User/mcp.json` si ce fichier existe | `mcpServers` |
| Amp | `~/.config/amp/settings.json` | Clé littérale `"amp.mcpServers"` |
| [Continue](https://docs.continue.dev/customize/deep-dives/mcp) | `~/.continue/mcpServers/skeel.json` | `mcpServers`, sans toucher à `config.yaml` |
| Factory Droid | `~/.factory/mcp.json` | `mcpServers` |
| Amazon Q CLI | `~/.aws/amazonq/mcp.json` | `mcpServers` |

T3 Code, Claude Desktop, Zed, Continue et Amazon Q CLI accèdent à la bibliothèque via MCP sans dossier d’import dédié. Agents Standard et les dossiers projets servent uniquement à l’import.

Sous Windows, macOS et Linux, activez **Lancer au démarrage** pour ouvrir Skeel en arrière-plan à chaque connexion (`--hidden`). Fermer la fenêtre la masque. Dans la zone de notification ou la barre des menus, utilisez le menu de l’icône pour **Ouvrir Skeel** ou **Quitter**.

> L’application de bureau démarre le serveur HTTP même lorsque le transport préféré est Stdio. Il écoute sur `127.0.0.1` sans authentification. Pour utiliser uniquement Stdio, quittez l’application via son icône.

## Activité et estimation des tokens

Le compteur persistant `~/.skeel/metrics.json` est commun aux processus Stdio et au serveur HTTP. Chaque appel à un des cinq outils incrémente le compteur correspondant, y compris si l’outil renvoie une erreur. Les écritures passent par un verrou interprocessus et un remplacement atomique. Le fichier contient les totaux et la date de dernière activité, sans les requêtes ni le contenu des réponses.

La méthode locale `local_chars_div_4` divise le nombre de caractères Unicode par quatre et arrondit à l’entier supérieur. Elle estime le texte que l’outil renvoie à l’agent. La facturation et le tokenizer du modèle peuvent donner des valeurs différentes.

- Pour `search`, `read` et `execute`, Skeel compare le coût de la réponse à la somme des coûts des fichiers `SKILL.md` installés au moment de l’appel. Si la réponse est plus longue, le gain vaut zéro.
- Pour `install` et `uninstall`, la référence est le coût de la réponse. Ces appels ne produisent aucune économie.
- Le **Bilan** de démarrage utilise les seuls skills importés, dédupliqués. Il additionne le coût de leur index de recherche et celui du plus grand `SKILL.md` retenu comme exemple. Ce calcul ne modifie jamais le compteur.

La remise à zéro dans **Activité** efface les cumuls. Elle conserve les skills et recalcule le coût de la bibliothèque actuelle.

## Les cinq outils MCP

Passez les paramètres par nom dans `params.arguments` de `tools/call`. Les paramètres sont des chaînes sauf indication contraire. Utilisez le slug pour `skill`.

| Outil | Obligatoire | Facultatif | Effet |
| --- | --- | --- | --- |
| `search` | Aucun | `query` (défaut `""`), `limit` (entier ≥ 1), `tag` | Classe les résultats par pertinence. Une requête vide liste les skills par nom. |
| `read` | `skill` | `path` (relatif, défaut `SKILL.md`) | Renvoie le texte du fichier, limité à 2 Mio. |
| `execute` | `code` | `skill`, `timeout_ms` (alias `timeoutMs`, entier ≥ 1) | Évalue le JavaScript. Le délai par défaut est de 5 000 ms, ajusté entre 100 et 30 000 ms. |
| `install` | `source` | `name`, `overwrite` (booléen, défaut `false`) | Accepte un chemin local, une URL HTTP(S) directe ou un lien GitHub vers un dépôt, un dossier (`tree`) ou un fichier (`blob`). Le nom fourni sert à calculer le slug. |
| `uninstall` | `skill` | Aucun | Supprime le skill de la bibliothèque centrale pour tous les clients. |

Les réponses MCP se lisent dans `result.content[0].text`. En cas de succès, `read` renvoie le texte brut et les autres outils du JSON sérialisé. Vérifiez `result.isError` avant de traiter la réponse.

### Exemple dans le Playground

Dans l’application de bureau, **Playground** permet de tester les cinq outils sur la bibliothèque réelle. Ouvrez **execute**, collez ce script puis utilisez **Ctrl+Entrée** ou **⌘+Entrée**. Il extrait un aperçu des trois premiers skills liés aux PDF et renvoie `[]` si la recherche est vide.

```js
const matches = skills.search("pdf", 3);
console.log("Résultats", matches.length);
matches.map(({ slug }) => ({
  slug,
  apercu: skills.read(slug).slice(0, 180),
  fichiers: skills.listFiles(slug)
}));
```

Le bac à sable `boa_engine` évalue le code de façon synchrone. La dernière expression devient `result`, accompagnée de `ok`, `logs`, `durationMs` et `error`. La variable globale `SKILL` contient le slug fourni à `execute` ou `null`. Utilisez `skills.list()` pour obtenir les slugs et `skills.search(query, limit, tag)` pour filtrer les résultats. L’installation et la désinstallation passent par les outils MCP dédiés.

> **Exécution locale.** `skills.runScript(slug, chemin, args)` lance un fichier de `scripts/` dans un processus système avec vos droits. Réservez cette fonction aux scripts vérifiés et aux clients de confiance.

## Développer, tester et créer un installateur

Installez Node.js avec npm, Rust avec Cargo et les [prérequis de Tauri v2](https://v2.tauri.app/start/prerequisites/) de votre système. Prévoyez les outils C++ Microsoft et WebView2 sous Windows, les outils de ligne de commande Xcode sous macOS, ou WebKitGTK et les bibliothèques AppIndicator sous Linux.

Depuis la racine du dépôt, les commandes sont identiques dans PowerShell sous Windows et dans un terminal sous macOS ou Linux.

```sh
# Installer les dépendances et lancer l’application de bureau
npm install
npm run tauri dev

# Exécuter les tests Rust, vérifier TypeScript et compiler l’interface
cargo test --manifest-path src-tauri/Cargo.toml
npm run build

# Produire les paquets Tauri pour le système courant
npm run tauri build
```

Les paquets se trouvent par défaut dans `src-tauri/target/release/bundle/`. La commande `npm run dev` seule sert la prévisualisation Vite sur le port 1420 avec des données simulées. Utilisez Tauri pour tester la bibliothèque locale et le moteur Boa.

### Installateur Windows avec Velopack

Depuis la racine du dépôt, utilisez Windows PowerShell 5.1 ou ultérieur avec la commande `vpk` dans le PATH ou le runtime .NET 8. En l’absence de `vpk`, le script télécharge la dernière version stable depuis NuGet et la réutilise depuis `.tools/vpk/`.

```powershell
# Compiler l’interface et skeel.exe puis créer l’installateur 0.1.0
npm run pack:velopack

# Réutiliser un exécutable release déjà compilé et préciser la version
npm run pack:velopack -- -SkipBuild -Version 0.1.1
```

Le script prépare `src-tauri/target/release/skeel.exe` dans `dist-velopack/stage/`, détecte son architecture Windows et utilise l’icône multi-résolution ainsi que [le splash 520 × 300](design/skeel-splash.png). Il affiche le chemin absolu et la taille de **`dist-velopack/releases/Skeel-win-Setup.exe`**. Les paquets restent locaux et non signés. Les modes `--mcp-stdio` et `mcp` démarrent directement le serveur, avant l’initialisation de Velopack et de Tauri.
