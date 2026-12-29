# Skeel pour Windows et Mac

Le site s’adresse aux personnes qui utilisent plusieurs assistants de développement. Dès le premier écran, on peut comparer le coût du chargement intégral de vingt skills publics avec celui d’une recherche et d’une lecture via Skeel. L’action principale permet d’obtenir Skeel pour Windows et Mac.

[Classeur vectoriel](../design/skeel-site/classeur.svg) · [Signature originale](../design/skeel-wordmark-black.svg)

## Direction artistique

Le symbole de Skeel évoque des feuilles qu’on écarte. Le classeur comporte vingt feuillets séparés. Chacun a son propre emplacement dans la pile, un numéro, une couleur et un pictogramme. Le repère de couverture suit la fiche qui dépasse. Le numéro et le nom du skill sont aussi visibles sous le dossier.

| Référence étudiée | Observation | Décision pour Skeel |
| --- | --- | --- |
| [Zed](https://zed.dev/) | L’éditeur, les fichiers et les modifications sont visibles dès l’entrée. | Les appels au serveur et le texte du fichier choisi peuvent être lus directement dans la page. |
| [Raycast](https://www.raycast.com/) | Le clavier montre le geste au cœur du lanceur. Le lien de téléchargement nomme la plateforme. | Les flèches changent la fiche active. L’action principale nomme le système détecté. |
| [Linear, évolution de l’interface](https://linear.app/now/behind-the-latest-design-refresh) | Les emplacements des commandes restent prévisibles. Les éléments d’orientation passent au second plan. | Les commandes du classeur gardent leur place, le texte du fichier est plus contrasté que les métadonnées. |
| [Inter, tailles optiques et chiffres](https://rsms.me/inter/) | Les petits caractères et les titres n’ont pas les mêmes besoins d’espacement. | Les titres sont resserrés. Les explications gardent des lignes courtes et un interligne généreux. |
| [JetBrains Mono, construction des glyphes](https://www.jetbrains.com/lp/mono/) | La hauteur des minuscules et la distinction des signes facilitent la lecture du code. | Les appels, identifiants et quantités utilisent une chasse fixe. Les boutons et instructions restent en sans-sérif. |

### Composition

- Sur le canevas de 1 440 px, le contenu occupe 1 240 px. Les deux colonnes de l’ouverture laissent la place au classeur et au comparatif. Le titre mesure 84 px. À 390 px, les marges sont de 24 px et le titre mesure environ 46 px.
- L’en-tête se replie à 920 px. Le contenu passe sur une colonne à 740 px. La comparaison précède toujours les liens de téléchargement et le classeur reste manipulable au toucher.
- Le fond papier `#F7F7F4`, l’encre `#101112` et le graphite de l’application donnent sa structure à la page. Le premier feuillet et le résultat du calcul reprennent la menthe de Skeel. Le lien du calcul utilise un vert plus sombre, `#06664D`, sur fond clair.
- Segoe UI correspond à la maquette Windows. Inter variable est fourni localement pour les systèmes dépourvus de Segoe UI. Les chemins et les chiffres utilisent Consolas ou une police à chasse fixe du système.
- Le classeur a été dessiné dans Argos, puis ses tracés ont été regroupés en formes SVG réutilisables dans [la page](./index.html).
- Le pied de page reprend le graphite de la démo et la [signature blanche](./assets/skeel-wordmark-white.svg) de 105 px. Les colonnes Produit et Ressources restent côte à côte sur mobile. Les liens vers le calcul, les extensions et les outils MCP ouvrent directement les rubriques correspondantes. Le dépôt GitHub et le retour en haut restent accessibles sur la dernière ligne.

### Gestes

Les flèches, le clic sur le dossier, le balayage horizontal et la liste sous le classeur ouvrent une fiche. Les touches gauche et droite feuillettent le dossier. Début et Fin rejoignent ses extrémités. La démo présente les vingt tâches par groupes de cinq. Le choix reste synchronisé avec le dossier et le calcul. Sur HTTP et HTTPS, chaque fiche a son URL, par exemple `?skill=pdf&lang=en`. Les boutons Précédent et Suivant du navigateur restaurent les choix.

La planche 05 d’Argos présente les pages 01, 02 et 10. Quand on tourne une page, sa feuille se range en 320 ms. Après un décalage de 100 ms, une autre feuille se lève de son propre emplacement en 490 ms. La préférence de réduction des animations supprime ces déplacements, les transitions et le défilement progressif.

Le comparatif ouvre le détail du coût. Les 21 clients et les informations d’installation utilisent des sections dépliables natives. Échap ferme le menu mobile.

### Langues

La planche 04 du document Argos présente le sélecteur ouvert sur ordinateur et sur mobile. Le nom de la langue reste écrit dans sa propre écriture. Chaque ligne associe ce nom à un [drapeau SVG local](./assets/flags/). Les drapeaux sont décoratifs pour les lecteurs d’écran. Le choix courant porte une coche et le focus clavier est entouré d’un trait vert. Les lignes mesurent au moins 44 px de haut.

Les flèches parcourent la liste. Début et Fin rejoignent ses extrémités. Entrée ou Espace valide la langue. Échap ferme le menu et rend le focus au bouton. Le changement de langue conserve la tâche, les rubriques ouvertes et l’ancre de la page. Les textes en chinois simplifié et traditionnel, japonais et coréen utilisent les polices du système adaptées à chaque écriture.

## Origine des estimations

La sélection provient du [classement de skills.sh](https://skills.sh/) et des répertoires [Anthropic](https://skills.sh/anthropics/skills), [Superpowers](https://skills.sh/obra/superpowers), [Vercel](https://skills.sh/vercel-labs/agent-skills) et [Supabase](https://skills.sh/supabase/agent-skills). Elle couvre notamment la conception d’interfaces, les documents, les navigateurs et les tests. Les liens du tableau renvoient à la révision mesurée de chaque fichier. La sélection est illustrative, sans classement interne.

### Scénario comparé

- **Chargement intégral**. Pour choisir un skill, l’utilisateur transmet les vingt fichiers `SKILL.md` complets au modèle. Ils représentent environ 50 106 tokens.
- **Recherche locale**. Skeel recherche dans ces vingt fichiers sur le PC. Le modèle reçoit la liste compacte des correspondances puis le seul fichier retenu. Pour Frontend Design, les cinq résultats coûtent environ 274 tokens et la lecture 2 341 tokens. La différence estimée est de 47 491 tokens, soit 94,8 % des instructions et résultats comparés.

Un agent qui utilise déjà le [chargement progressif](https://agentskills.io/specification#progressive-disclosure) peut consommer beaucoup moins que le premier scénario. Ces chiffres ne prédisent ni la taille d’une conversation entière, ni la facture d’un modèle.

### Reproduire les mesures

1. Dans une bibliothèque isolée, placer les vingt fichiers liés ci-dessous sous `skills/<slug>/SKILL.md`, en conservant les octets d’origine. Les noms des répertoires correspondent aux identifiants du tableau.
2. Lancer l’exécutable local avec `--mcp-stdio` et `SKEEL_HOME` pointant sur cette bibliothèque. Pour chaque ligne, demander `search` avec le paramètre `query` indiqué et `limit: 5` pour conserver le format liste, puis `read` avec `skill` égal au premier identifiant retourné. Le premier résultat correspondait au fichier attendu pour les vingt requêtes. Comparer aussi `search` avec le slug exact sans filtre à la réponse de `read`. Les contenus doivent être identiques.
3. Compter les caractères Unicode du texte de chaque réponse MCP, y compris les résultats de recherche supplémentaires et les tags renvoyés. Appliquer la [méthode de Skeel](../src-tauri/src/metrics.rs) en divisant par quatre et en arrondissant chaque réponse au supérieur. Additionner les vingt lectures pour obtenir le total de référence. Pour chaque tâche, additionner uniquement la recherche et sa lecture.
4. Le site conserve les nombres de caractères, les requêtes et les liens dans [skills.js](./skills.js). Les textes d’origine restent dans leurs dépôts respectifs. Les résultats s’affichent sans installation des skills, sans exécution de leurs scripts et sans appel externe au chargement du site.

Le calcul exclut les requêtes, les définitions des outils, les enveloppes du protocole, les fichiers annexes et les autres messages. Une évolution du [format compact](../src-tauri/src/mcp.rs) ou des suggestions de tags peut modifier la taille de la recherche. Les traductions des tâches ne changent pas les fichiers ni les requêtes mesurés.

| Fichier source | Requête | Résultats | Lecture estimée | Recherche estimée | Total estimé |
| --- | --- | ---: | ---: | ---: | ---: |
| [frontend-design](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/frontend-design/SKILL.md) | `frontend design` | 5 | 2341 | 274 | 2615 |
| [pdf](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/pdf/SKILL.md) | `merge pdf` | 5 | 2006 | 262 | 2268 |
| [agent-browser](https://github.com/vercel-labs/agent-browser/blob/e461e8e92fc8b90d1952259f52b0351045ee6594/skills/agent-browser/SKILL.md) | `browser automation` | 5 | 894 | 240 | 1134 |
| [brainstorming](https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/brainstorming/SKILL.md) | `brainstorming` | 2 | 4427 | 89 | 4516 |
| [xlsx](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/xlsx/SKILL.md) | `spreadsheet formulas` | 2 | 2430 | 104 | 2534 |
| [vercel-react-best-practices](https://github.com/vercel-labs/agent-skills/blob/18e8440f8e9eebe072fe1617bf19af957e942a97/skills/react-best-practices/SKILL.md) | `react performance` | 5 | 1814 | 277 | 2091 |
| [skill-creator](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/skill-creator/SKILL.md) | `create skill` | 5 | 8247 | 267 | 8514 |
| [pptx](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/pptx/SKILL.md) | `presentation slides` | 1 | 7043 | 54 | 7097 |
| [systematic-debugging](https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/systematic-debugging/SKILL.md) | `debugging` | 3 | 2378 | 132 | 2510 |
| [remotion-best-practices](https://github.com/remotion-dev/skills/blob/f5a5c35113cc558a1cadb5c2c1201adbdba368e3/skills/remotion-best-practices/SKILL.md) | `remotion video` | 2 | 1292 | 81 | 1373 |
| [mcp-builder](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/mcp-builder/SKILL.md) | `mcp server` | 5 | 2773 | 241 | 3014 |
| [docx](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/docx/SKILL.md) | `word document` | 5 | 1861 | 259 | 2120 |
| [supabase-postgres-best-practices](https://github.com/supabase/agent-skills/blob/c9be0e931b7930f7d02126d04774d904c381e7d7/skills/supabase-postgres-best-practices/SKILL.md) | `postgres query` | 3 | 808 | 164 | 972 |
| [web-design-guidelines](https://github.com/vercel-labs/agent-skills/blob/18e8440f8e9eebe072fe1617bf19af957e942a97/skills/web-design-guidelines/SKILL.md) | `web design guidelines` | 5 | 520 | 268 | 788 |
| [test-driven-development](https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/test-driven-development/SKILL.md) | `test driven development` | 5 | 2389 | 223 | 2612 |
| [canvas-design](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/canvas-design/SKILL.md) | `poster design` | 5 | 2985 | 274 | 3259 |
| [find-skills](https://github.com/vercel-labs/skills/blob/d39719a60cc463f507bec94c362b15b2bdd08a4e/skills/find-skills/SKILL.md) | `find skills` | 5 | 1637 | 237 | 1874 |
| [webapp-testing](https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/webapp-testing/SKILL.md) | `webapp testing` | 5 | 966 | 252 | 1218 |
| [writing-plans](https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/writing-plans/SKILL.md) | `writing plans` | 5 | 2573 | 242 | 2815 |
| [vercel-composition-patterns](https://github.com/vercel-labs/agent-skills/blob/18e8440f8e9eebe072fe1617bf19af957e942a97/skills/composition-patterns/SKILL.md) | `react composition` | 5 | 722 | 244 | 966 |

## Intégration statique

Servir uniquement `index.html`, `site.css`, `site.js`, `locales.js`, `skills.js` et `assets/` sur https://skeel.azks.fr/. Les ressources ont des chemins relatifs et aucun outil de compilation n’est requis. La page s’ouvre en français, y compris sans JavaScript. Le paramètre `?lang=` accepte `fr`, `en`, `de`, `zh-Hans`, `zh-Hant`, `ja` et `ko`. Le sélecteur modifie l’URL sur HTTP et HTTPS, sans cookie ni stockage local.

Le site propose les deux plateformes et place la version Mac en premier sur macOS. Les cinq liens pointent directement vers les fichiers de la dernière version stable sur GitHub. Vérifier leurs empreintes avant de mettre le site en ligne.

[Guide d’installation](https://github.com/azksama/Skeel#installation) · [Extensions Chrome et Firefox](https://github.com/azksama/Skeel#extensions-chrome-et-firefox)

### Ressources

La police Inter Latin variable provient de [Fontsource](https://fontsource.org/fonts/inter) sous [licence OFL](./assets/inter-LICENSE.txt). Les pictogrammes des cinq clients et de GitHub proviennent de [Lobe Icons](https://github.com/lobehub/lobe-icons), paquet `@lobehub/icons-static-svg` 1.107.0 sous [licence MIT](./assets/lobe-LICENSE.txt). Les marques appartiennent à leurs titulaires.
