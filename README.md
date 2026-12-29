# Skeel

**Une bibliothèque de skills pour tous vos éditeurs.** Au lieu de charger toutes les instructions à chaque tâche, votre agent recherche les skills utiles via MCP puis lit uniquement ceux dont il a besoin. L’accueil montre les tokens utilisés et économisés, avec le détail du calcul dans [Activité](#activité-et-estimation-des-tokens).

[Site officiel](https://skeel.azks.fr/) · [Mac Apple Silicon et Intel](https://github.com/azksama/Skeel/releases/latest/download/Skeel-mac-Universal.dmg) · [Installer pour Windows x64](https://github.com/azksama/Skeel/releases/latest/download/Skeel-win-Setup.exe) · [Version portable](https://github.com/azksama/Skeel/releases/latest/download/Skeel-win-Portable.zip) · [Chrome et Firefox](#extensions-chrome-et-firefox) · [Toutes les versions](https://github.com/azksama/Skeel/releases)

## Installation

**macOS 12 ou ultérieur** — Ouvrez [Skeel-mac-Universal.dmg](https://github.com/azksama/Skeel/releases/latest/download/Skeel-mac-Universal.dmg) et faites glisser Skeel dans Applications. La même application contient les architectures Apple Silicon et Intel. Sa signature locale ne comporte ni Developer ID ni notarisation Apple. macOS peut bloquer la première ouverture. Vérifiez le fichier avec `shasum -a 256 Skeel-mac-Universal.dmg` et comparez le résultat à [SHA256SUMS.txt](https://github.com/azksama/Skeel/releases/latest/download/SHA256SUMS.txt).

**Windows x64** — Téléchargez et lancez [Skeel-win-Setup.exe](https://github.com/azksama/Skeel/releases/latest/download/Skeel-win-Setup.exe). L’installation Velopack pour Windows x64 utilise WebView2. Les exécutables de cette version ne portent pas de signature Authenticode. Vous pouvez comparer leur empreinte avec [SHA256SUMS.txt](https://github.com/azksama/Skeel/releases/latest/download/SHA256SUMS.txt) via `Get-FileHash .\Skeel-win-Setup.exe -Algorithm SHA256` dans PowerShell. Si vous utilisiez la version 0.1.0, quittez-la depuis la zone de notification avant de lancer cet installateur.

Pour la version portable, extrayez le ZIP complet et lancez `Skeel.exe` à la racine. Elle utilise la même bibliothèque locale. Gardez le dossier à un emplacement stable si des éditeurs utilisent son exécutable. Pour associer les liens du navigateur, ouvrez **Réglages → Intégrations**.

L’accueil donne accès à l’import, au catalogue, aux mises à jour et aux copies locales. Cliquez sur les statistiques pour ouvrir Activité. Survolez le point à côté de Réduire ou placez-y le focus pour vérifier l’état et le port du serveur HTTP MCP. Cliquez dessus pour ouvrir les réglages.

### Mettre à jour Skeel

Dans **Réglages → Mises à jour**, choisissez **Stable** ou **Bêta**. Le canal Bêta inclut les versions stables plus récentes. Après la configuration initiale, Skeel consulte les publications GitHub au démarrage puis toutes les six heures. Vous pouvez désactiver ce contrôle ou le lancer manuellement.

Skeel vérifie la signature Ed25519 du manifeste avec la clé publique intégrée. Sur Mac, téléchargez le nouveau DMG, quittez Skeel et remplacez l’application. Sous Windows, seul **Installer et redémarrer** autorise le téléchargement du paquet et son application après contrôle SHA-256. **Plus tard** conserve la version en cours. Terminez les tâches qui utilisent le MCP avant le redémarrage.

## Compte GitHub

Dans **Réglages → Intégrations → Connecter GitHub**, utilisez le compte déjà connecté à GitHub CLI ou créez un jeton à permissions fines. Pour un dépôt privé, sélectionnez le dépôt et accordez **Contents → Read-only**. L’organisation peut devoir approuver le jeton. L’application vérifie le compte, affiche le quota restant et l’heure de renouvellement. Le [quota REST habituel de GitHub](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) passe de 60 requêtes par heure et par IP à 5 000 par utilisateur authentifié. Les autres limites de GitHub s’appliquent toujours.

Pour la connexion CLI, lancez `gh auth status --hostname github.com`, puis `gh auth login --hostname github.com` si nécessaire. Sous Windows, `(Get-Command gh).Source` indique l’exécutable utilisé. Skeel vérifie les dossiers habituels de GitHub CLI, WinGet, Scoop et Chocolatey ainsi que les chemins d’application enregistrés. Pour éviter d’exécuter un programme fourni par un skill, il ignore les exécutables arbitraires du répertoire courant. **Rechercher GitHub CLI** relance la détection. Pour une installation personnalisée hors de ces emplacements, utilisez le jeton à permissions fines.

Le Gestionnaire d’identifiants Windows conserve le nom du compte CLI ou le jeton personnel, séparément pour chaque bibliothèque. Les autres plateformes limitent la connexion à la session. Seule l’API `https://api.github.com` reçoit le jeton, avec les redirections automatiques désactivées. Pour un dépôt renommé, Skeel accepte uniquement une référence numérique de dépôt sur cette même API, vérifie son nom et enregistre son nouveau nom à la mise à jour. Pour un dépôt privé, collez l’adresse du dossier dans **Mes skills → Installer**. Un sélecteur apparaît si plusieurs skills sont disponibles. Skeel télécharge les fichiers sélectionnés par l’API GitHub et contrôle leur contenu. Les téléchargements publics sur les CDN restent anonymes. Le MCP ne peut pas emprunter la connexion pour installer un skill privé. Après son installation dans l’application, les agents reliés au MCP peuvent le lire.

**Déconnecter** oublie l’association dans Skeel et conserve la session GitHub CLI. Pour révoquer un jeton personnel, utilisez les réglages de votre compte GitHub.

## Extensions Chrome et Firefox

1. Dans **Réglages → Intégrations**, vérifiez les liens `skeel://`. Skeel détecte les navigateurs Windows enregistrés et les installations courantes sous Windows et macOS. Cliquez sur **Installer** à côté du navigateur ou sur **Navigateur non détecté** pour choisir sa famille. L’application prépare les fichiers localement dans `~/.skeel/browser-extensions/`. Vous pouvez aussi télécharger et décompresser l’une des deux archives ci-dessous.
2. Confirmez le chargement dans le navigateur. Si le navigateur refuse l’ouverture directe de sa page interne, copiez l’adresse affichée dans sa barre d’adresse.
   - [Chrome et variantes Chromium](https://github.com/azksama/Skeel/releases/latest/download/Skeel-Chrome.zip), dont Helium, Brave et Edge. Ouvrez la page des extensions (par exemple `chrome://extensions`), activez le mode développeur, puis **Charger l’extension non empaquetée**. Choisissez le dossier indiqué et conservez-le.
   - [Firefox et variantes](https://github.com/azksama/Skeel/releases/latest/download/Skeel-Firefox.zip), dont Zen. Dans `about:debugging#/runtime/this-firefox`, cliquez sur **Charger un module complémentaire temporaire** et choisissez le fichier `manifest.json`. Ce module non signé doit être [rechargé après chaque redémarrage](https://extensionworkshop.com/documentation/develop/temporary-installation-in-firefox/).
3. Ouvrez une fiche sur [skills.sh](https://www.skills.sh/vercel-labs/skills/find-skills) ou un [dépôt GitHub](https://github.com/anthropics/skills). Cliquez sur **Ajouter à Skeel** et acceptez l’ouverture de l’application. Le bouton suit les langues préférées du navigateur et apparaît au-dessus d’**Installs** sur skills.sh. Pour un dépôt, cliquez sur **Voir les skills**. Vérifiez le dépôt et le dossier proposés avant de confirmer l’ajout.

Les extensions reconnaissent aussi des fiches de [Awesome GitHub Copilot](https://awesome-copilot.github.com/skills/), [SkillsMP](https://skillsmp.com/skills), [LobeHub](https://lobehub.com/skills), [Skills Directory](https://www.skillsdirectory.com/), [SkillHub](https://www.skillhub.club/skills), [SkillsLLM](https://skillsllm.com/), [SkillsKit](https://www.skillskit.dev/) et [Skills.rest](https://skills.rest/). L’extension construit un lien GitHub à partir d’une source identifiable. Elle n’exécute aucune commande de la page, n’accède ni aux cookies ni au MCP et ne télécharge aucun fichier. Les annuaires ne garantissent pas la fiabilité des skills. Si une fiche est ambiguë, utilisez **Mes skills → Installer** avec l’adresse du dossier GitHub. Les archives sont distribuées hors boutique.

## Premier démarrage en cinq étapes

1. **Langue** — Choisissez le français, l’anglais, l’allemand, le chinois simplifié ou traditionnel, le japonais ou le coréen.
2. **Connexion MCP** — Sélectionnez les éditeurs à connecter parmi les [21 clients pris en charge](#les-21-clients-mcp) et choisissez Stdio ou HTTP local.
3. **Import** — Vérifiez les chemins et sélectionnez les skills à copier. Skeel conserve les originaux par défaut.
4. **Intégrations** — Activez si vous le souhaitez la synchronisation, connectez votre compte GitHub et préparez l’extension pour vos navigateurs.
5. **Bilan** — Comparez le coût estimé des skills importés à celui d’une recherche suivie de la lecture du seul exemple indiqué. Ouvrez ensuite l’accueil.

Vous pouvez passer la configuration et la relancer depuis les réglages. L’icône du bureau, les trois lames blanches de la zone de notification et l’écran d’installation Windows utilisent le [Logo 5 d’Argos Design](design/skeel-interfaces.md#identité).

## Bibliothèque et passage depuis SkillMode

Dans **Mes skills**, chaque ligne indique le nombre estimé de tokens de `SKILL.md`, hors références. Le pied du lecteur affiche la taille en octets et le poids en tokens du fichier ouvert. Ces indications sont calculées localement, sans enregistrer d’appel MCP.

Chaque skill occupe un dossier `~/.skeel/skills/<slug>/` avec un fichier `SKILL.md` et, éventuellement, des références et des scripts. Le **slug** est l’identifiant renvoyé par `search`. Les réglages sont dans `~/.skeel/settings.json`.

Skeel choisit le premier dossier configuré par `SKEEL_HOME`, puis `SKILLMODE_HOME`, puis utilise `~/.skeel`. L’ancien dossier `~/.skillmode` reste intact. Pour le réutiliser, donnez son chemin absolu à `SKEEL_HOME` pour l’application **et** les éditeurs qui lancent Stdio. Vous pouvez aussi importer une copie des anciens skills dans la nouvelle bibliothèque. Skeel lit les métadonnées `.skillmode-meta.json` et écrit les nouvelles dans `.skeel-meta.json`.

## Synchronisation automatique des éditeurs

Dans **Intégrations**, activez **Synchroniser les skills des éditeurs** et confirmez. L’option est désactivée par défaut. Une fois la configuration terminée, tant que l’application est ouverte, même réduite, Skeel vérifie les dossiers habituels des éditeurs toutes les 30 secondes. Tous les skills existants et futurs sont concernés, même ceux qui ont été désélectionnés pendant l’import manuel. Les dossiers de projets ajoutés à la main sont exclus.

Après deux contrôles identiques, Skeel importe les nouveaux skills sans écraser les versions existantes. Pour chaque copie intégralement vérifiée, y compris les doublons identiques, Skeel déplace l’original hors de l’éditeur dans `~/.skeel/backups/harnesses/sync-…/original/`. Le fichier voisin `source.json` indique l’ancien emplacement. Pour remettre un original, désactivez la synchronisation et replacez cette copie dans son dossier. Les conflits, liens, guides Skeel, composants système, dossiers contenant des éléments exclus de l’import et sources qui ne peuvent pas être déplacées restent en place. **Accueil → Copies locales** permet de comparer les copies restantes.

## Importer ses skills

1. Ouvrez **Accueil → Importer des skills** et vérifiez les chemins détectés. Laissez **Supprimer les sources après copie vérifiée** désactivé pour conserver les originaux.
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

## Dossiers et collections

Dans **Mes skills → Installer**, choisissez un dossier local ou collez le lien GitHub d’un dossier. Dans la liste, cochez les skills voulus ou cliquez sur **Tout sélectionner**. La sélection porte sur les résultats visibles si vous avez lancé une recherche. Les skills déjà présents sont conservés lors d’un ajout groupé. Les erreurs sont affichées individuellement et vous pouvez réessayer les éléments restants.

Un dossier de skill est copié avec ses sous-dossiers, notamment `references/`, `scripts/` et `assets/`. Les liens symboliques, les métadonnées internes et certains dossiers techniques tels que `.git` et `node_modules` sont exclus ou refusés. Les liens externes au dossier ne sont pas suivis. Une URL GitHub vers `SKILL.md` désigne son dossier. Pour un fichier `SKILL.md` local, activez **Inclure tout le dossier du skill** si vous souhaitez importer les fichiers voisins.

Dans **Mes skills**, ouvrez le sélecteur au-dessus de la recherche. Les collections automatiques rassemblent au moins deux skills du même dépôt, du même propriétaire GitHub ou du même auteur déclaré dans `author`, `creator` ou `metadata.author`. Le rapprochement ignore la casse. Les groupes identiques sont dédupliqués. Ces indications aident au classement et ne certifient pas l’identité de l’auteur. Utilisez le dossier **+** pour enregistrer une sélection personnelle puis le crayon pour la modifier ou la supprimer. Un skill peut appartenir à plusieurs collections. Supprimer une collection conserve tous les fichiers.

## Catalogue, sources et mises à jour des skills

Depuis **Accueil → Parcourir le catalogue**, cherchez un des [46 skills sélectionnés](src/catalog.json) et cliquez sur **Installer**. Skeel télécharge le dossier complet de la révision GitHub vérifiée, y compris les références et les scripts. Il ne lance aucun script pendant l’installation. Vérifiez la provenance et les instructions avant de les confier à un agent.

Un petit classifieur local attribue des tags à partir du texte, en complément des tags de l’auteur. Les 71 catégories sont apprises à la compilation à partir d’[exemples](src-tauri/data/training.tsv) et d’[expressions caractéristiques](src-tauri/data/topics.tsv) avec des vecteurs TF-IDF et des centroïdes de classe. Le titre, la description et les expressions caractéristiques ont plus de poids. Le modèle peut s’abstenir si les indices sont insuffisants. Sur les 46 fiches du [test interne](scripts/check-tags.mjs), 78 des 85 tags proposés sont acceptés par la grille de référence, contre 63 sur 102 en 0.3.0. Ce jeu a aussi servi au réglage du modèle. La précision sur d’autres bibliothèques reste à mesurer. Le contenu ne quitte pas la machine pour ce classement et les fichiers d’origine restent intacts.

**Accueil → Mises à jour** montre la source, la révision connue et les changements disponibles. Skeel reconnaît les liens GitHub, les métadonnées Git, les fichiers de verrouillage et les déclarations du `SKILL.md`. Il compare aussi les fichiers à un [index local](src-tauri/data/sources.tsv) de 2 616 versions historiques de dix dépôts publics. Les indices partiels sont à confirmer. Un nom seul ne donne jamais l’autorisation d’installer une mise à jour. Pour une source inconnue ou déplacée, utilisez **Associer** ou **Source** et indiquez le dossier GitHub exact.

- **Vérifier maintenant** compare les fichiers du skill à la révision du dépôt. Un changement ailleurs dans le dépôt ne déclenche pas de mise à jour. La vérification utilise l’API de GitHub avec votre [compte facultatif](#compte-github). Pour les dépôts privés, ce compte doit toujours avoir accès au contenu.
- **Tout mettre à jour** propose toutes les versions disponibles. Cochez des skills pour ne mettre à jour que la sélection. Une recherche ou un filtre limite l’action aux résultats affichés. Vérifiez la liste avant de confirmer. Une révision ou une copie locale modifiée entre-temps est écartée sans bloquer les autres mises à jour.
- **Mettre à jour** installe la version proposée. La vérification périodique est indépendante du choix **Mise à jour automatique**, désactivé par défaut pour chaque skill. Activez cette dernière option uniquement pour les auteurs auxquels vous faites confiance.
- Une modification locale d’un skill suivi suspend les mises à jour. La disparition du dossier distant préserve la copie locale. Avant chaque remplacement, la version existante est mise de côté dans `~/.skeel/backups/<slug>/`. **Restaurer** récupère la copie précédente et suspend l’automatisation.
- **Accueil → Copies locales** distingue les copies identiques, les contenus divergents et les homonymes dans les dossiers des éditeurs. Vous pouvez copier le chemin et comparer les fichiers. Cette vue ne supprime rien.

## Connecter un éditeur

Dans **Éditeurs**, choisissez le transport, puis cliquez sur **Installer** pour un éditeur ou sur **Installer sur les éditeurs détectés**. Relancez le client si nécessaire et vérifiez que le serveur `skeel` expose les cinq outils.

À la connexion, Skeel ajoute un [court guide en anglais](src-tauri/data/guide.md) dans `skeel/SKILL.md` du premier dossier de skills pris en charge. T3 Code utilise le dossier partagé `~/.agents/skills`. Si le client ne propose pas de dossier, le serveur transmet l’instruction à l’initialisation MCP. Pour les éditeurs déjà connectés, **Réglages → Mises à jour → Installer le guide** complète les guides manquants. Les fichiers personnels sont préservés. Un guide partagé reste en place tant qu’un client connecté l’utilise.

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

Le compteur persistant `~/.skeel/metrics.json` est commun aux processus Stdio et au serveur HTTP. Chaque appel à un des cinq outils incrémente le compteur correspondant, y compris si l’outil renvoie une erreur. Les écritures passent par un verrou interprocessus et un remplacement atomique. Le fichier conserve les cumuls, la date de dernière activité et les compteurs quotidiens par outil sur 90 jours, sans les requêtes ni le contenu des réponses.

Dans **Activité**, choisissez 7, 30 ou 90 jours, aujourd’hui inclus. Survolez une courbe ou utilisez les flèches du clavier pour lire le détail de la journée. Les courbes comparent le chargement intégral (**Sans Skeel**) et les réponses effectivement renvoyées (**Avec Skeel**) en tokens ou en dollars. Le tableau permet de passer du modèle au jour ou à l’outil MCP. Le gain moyen divise les tokens économisés par le nombre total d’appels de cette période. Les cumuls antérieurs à la 0.3.1 restent visibles sous le tableau. Le détail par date commence au premier appel après la mise à niveau.

La méthode locale `local_chars_div_4` divise le nombre de caractères Unicode par quatre et arrondit à l’entier supérieur. Elle estime le texte que l’outil renvoie à l’agent. La facturation et le tokenizer du modèle peuvent donner des valeurs différentes.

- Une recherche et les lectures consécutives des skills qu’elle a renvoyés partagent **un seul chargement intégral**. Skeel déduit le texte des résultats puis chaque réponse de lecture, extraits inclus. Exemple avec Frontend Design dans la démo du site, 50 106 − 274 − 2 341 = **47 491 tokens économisés**. Le gain de la séquence est attribué à la recherche et ne descend jamais sous zéro. Le tableau compte séparément les tokens consommés par chaque outil.
- Le serveur rapproche ces appels en mémoire pendant cinq minutes, sur le même jour local et pour le même modèle reconnu. Une nouvelle recherche, un autre outil, une lecture hors résultats, une remise à zéro ou une écriture d’un autre processus coupe le rapprochement. Il s’agit d’une estimation, car deux clients HTTP peuvent partager un serveur. Une lecture isolée ou un appel `execute` dispose de sa propre référence. Les erreurs ne produisent aucune économie.
- Avant la 0.3.1, chaque lecture pouvait compter un autre chargement complet. Ces anciens cumuls, signalés dans l’application, peuvent surestimer les gains. Leur ordre d’exécution n’a pas été conservé et ne peut pas être reconstitué.
- Pour `install` et `uninstall`, la référence est le coût de la réponse. Ces appels ne produisent aucune économie.
- Le **Bilan** de démarrage utilise les seuls skills importés, dédupliqués. Il additionne le coût de leur index de recherche et celui du plus grand `SKILL.md` retenu comme exemple. Ce calcul ne modifie jamais le compteur.

### Économie au tarif API

**Accueil** affiche un équivalent en dollars. Dans **Activité**, cliquez sur **Économie API estimée** pour afficher la répartition et choisir le modèle de référence ou un tarif personnalisé en USD par million de tokens d’entrée. Chaque colonne de prix additionne, pour chaque modèle, le nombre de tokens multiplié par son tarif et divisé par un million. La différence avant arrondi donne l’économie. Le calcul porte sur les réponses de Skeel et n’inclut pas les autres échanges de la conversation. La période sélectionnée dispose de son propre montant.

Le [protocole MCP](https://modelcontextprotocol.io/specification/2025-11-25/schema#calltoolrequestparams) ne requiert pas d’identifiant de modèle. Si le client connaît le modèle, il peut renseigner `params._meta["skeel.azks.fr/model"]`, `params._meta.model` ou `params._meta.modelId` sur chaque `tools/call`. Un processus Stdio dédié peut également déclarer `SKEEL_MODEL`. Seuls les identifiants reconnus sont comptabilisés séparément. Les appels sans modèle reconnu et les cumuls antérieurs suivent le modèle de référence, initialement **GPT-6.3 Astra**. Ce choix est modifiable et ne présume pas du modèle utilisé. Changer la référence recalcule uniquement cette part.

La [grille locale](src/api-pricing.json) utilise les prix standard d’entrée texte en contexte court, relevés le 29 décembre 2026 chez [OpenAI](https://developers.openai.com/api/docs/pricing/), [Anthropic](https://platform.claude.com/docs/en/about-claude/pricing) et [Google](https://aistudio.google.com/docs/pricing). Le contexte long, les tarifs régionaux, les caches, les lots, les abonnements et les remises ne sont pas pris en compte. Le calcul local repose sur le scénario de chargement intégral décrit ci-dessus. Il ne consulte aucun compte de facturation.

La remise à zéro dans **Activité** efface les cumuls et l’historique quotidien. Elle conserve les skills et recalcule le coût de la bibliothèque actuelle.

## Les cinq outils MCP

Passez les paramètres par nom dans `params.arguments` de `tools/call`. Les paramètres sont des chaînes sauf indication contraire. Utilisez le slug pour `skill`.

| Outil | Obligatoire | Facultatif | Effet |
| --- | --- | --- | --- |
| `search` | Aucun | `query` (défaut `""`), `limit` (entier ≥ 1), `tag`, `detail` | Une correspondance exacte et unique du slug ou du nom renvoie directement le texte de `SKILL.md`. Sinon, jusqu’à cinq résultats compacts. Sans requête, liste tout l’index. Spécifiez `limit`, `tag` ou `detail: true` pour toujours obtenir une liste. `detail: true` ajoute les métadonnées complètes. |
| `read` | `skill` | `path` (relatif, défaut `SKILL.md`), `offset` (≥ 0), `length` (≥ 1) | Renvoie tout le fichier ou un extrait en caractères Unicode. Le fichier est limité à 2 Mio. Si le slug est absent, l’erreur contient jusqu’à trois identifiants proches dans `suggestions`. Aucun autre fichier n’est ouvert à sa place. |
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

Avec un slug connu, appelez directement `read`. En cas de nom ambigu, choisissez un slug parmi les résultats de `search`. Les rapprochements approximatifs servent uniquement aux suggestions. Une erreur de chemin ou un fichier de référence manquant ne déclenche pas de substitution. Dans `execute`, `skills.search()` renvoie toujours une liste.

Le bac à sable `boa_engine` évalue le code de façon synchrone. La dernière expression devient `result`, accompagnée de `ok`, `logs`, `durationMs` et `error`. La variable globale `SKILL` contient le slug fourni à `execute` ou `null`. Utilisez `skills.list()` pour obtenir les slugs et `skills.search(query, limit, tag)` pour filtrer les résultats. L’installation et la désinstallation passent par les outils MCP dédiés.

> **Exécution locale.** `skills.runScript(slug, chemin, args)` lance un fichier de `scripts/` dans un processus système avec vos droits. Réservez cette fonction aux scripts vérifiés et aux clients de confiance.

## Développer, tester et créer un installateur

Installez Node.js avec npm, Rust avec Cargo et les [prérequis de Tauri v2](https://v2.tauri.app/start/prerequisites/) de votre système. Prévoyez les outils C++ Microsoft et WebView2 sous Windows, les outils de ligne de commande Xcode sous macOS, ou WebKitGTK et les bibliothèques AppIndicator sous Linux.

Depuis la racine du dépôt, les commandes sont identiques dans PowerShell sous Windows et dans un terminal sous macOS ou Linux.

```sh
# Installer les dépendances et lancer l’application de bureau
npm install
npm run tauri dev

# Vérifier Rust, TypeScript, les traductions et l’interface en mémoire
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run build
npx playwright install chromium
npm run test:ui

# Produire les paquets Tauri pour le système courant
npm run tauri build
```

Les paquets se trouvent par défaut dans `src-tauri/target/release/bundle/`. La commande `npm run dev` seule sert la prévisualisation Vite sur le port 1420 avec des données simulées. Utilisez Tauri pour tester la bibliothèque locale et le moteur Boa.

### Image macOS universelle

Depuis un Mac, installez les deux cibles avec `rustup target add aarch64-apple-darwin x86_64-apple-darwin` puis lancez `bash scripts/pack-macos.sh` après `npm ci`. Le [workflow macOS](.github/workflows/macos.yml) fabrique et vérifie l’application, les deux architectures, la signature locale, les appels MCP et le DMG dans `dist-macos/`.

### Installateur Windows avec Velopack

Depuis la racine du dépôt, utilisez Windows PowerShell 5.1 ou ultérieur avec la commande `vpk` dans le PATH ou le runtime .NET 8. En l’absence de `vpk`, le script télécharge la dernière version stable depuis NuGet et la réutilise depuis `.tools/vpk/`.

```powershell
npm run pack:velopack
npm run pack:extensions
npm run test:desktop
```

Le script utilise la version du projet, le [visuel Argos de 520 × 300](design/skeel-splash.png) et l’icône Windows. Les sorties sont dans `dist-velopack/<version>/releases/` et `dist-extensions/`. Les modes `--mcp-stdio` et `mcp` démarrent le serveur avant Velopack et Tauri.

Pour la publication officielle, `npm run pack:velopack -- -SignFeed` requiert la clé privée du responsable de publication, protégée par DPAPI hors du dépôt. Publiez le paquet complet, le manifeste et sa signature sous le tag correspondant, par exemple `v0.3.1` pour `releases.win.json`. Les versions `X.Y.Z-beta.N` utilisent `releases.win-beta.json` et une préversion GitHub. La clé publique est dans [update-key.hex](src-tauri/data/update-key.hex). Le contrôle `.\scripts\sign-update.ps1 -Feed <chemin> -VerifyOnly` vérifie la signature et les paquets sans clé privée.

### Vérifications supplémentaires

- `node scripts/check-tags.mjs` évalue le classement local des 46 fiches épinglées. `node scripts/test-site-ui.mjs` vérifie les sept langues du site sur quatre profils de navigateur avec Chromium.
- `npm run test:desktop` lance le binaire Windows dans un profil de test temporaire, avec une bibliothèque isolée et des ports libres. La variable `SKEEL_LIVE_GITHUB=1` ajoute le téléchargement de skills publics. Le test des mises à jour groupées utilise une bibliothèque temporaire. Avec `SKEEL_TEST_CLI=1`, il vérifie aussi un compte GitHub CLI existant et oublie le lien de test. Si Skeel tourne déjà, utilisez un binaire de recette construit avec un identifiant Tauri distinct.
- `npm run test:extensions` utilise les deux dossiers générés par `pack:extensions`. Installez les moteurs avec `npx playwright install chromium firefox` et fournissez le chemin du module `web-ext` 10 via `SKEEL_WEB_EXT`. Utilisez `SKEEL_LIVE_GITHUB=1` pour tester les pages GitHub réelles. La variable `SKEEL_LIVE_DIRECTORIES=1` ajoute les tests de fiches réelles des annuaires joignables.
- Pour régénérer les empreintes, clonez sans checkout les six dépôts du catalogue dans un même dossier, sous la forme `auteur_depot`. Conservez l’URL HTTPS d’origine avec le suffixe `.git`, puis exécutez `node scripts/index-sources.mjs <dossier>`.
- Le [site vitrine](site/index.html) est un site statique séparé. Les repères de conception de [l’application](design/skeel-interfaces.md) et du [site](site/DESIGN.md) décrivent les maquettes Argos Design. Après compilation du binaire Windows, `npm run test:site` télécharge les 20 fichiers publics épinglés et reproduit les recherches et les lectures via Stdio dans un dossier temporaire.
