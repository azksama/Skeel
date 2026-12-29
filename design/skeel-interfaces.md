# Skeel · Repères d’intégration

Ouvrir [la maquette Argos](skillmode-redesign.ads) et lancer la prévisualisation sur **Démarrage · 1 · Langue**. Le document comprend 28 planches, dont les parcours de l’application, les composants, l’identité, l’installateur Windows et l’extension GitHub. Les exemples sont locaux à la maquette. La prévisualisation ne lit ni ne modifie les skills, les éditeurs ou le serveur de la personne.

## Parcours à essayer

1. Choisir **Continuer**, **Connecter 5 éditeurs** puis **Importer 12 skills**. Le bilan présente le gain estimé pour une requête qui utilise le skill `accessibility`. **Ouvrir Skeel** mène à **07 · Accueil**.
2. Dans **Mes skills**, passer de `SKILL.md` à `references/` et `scripts/`. La liste et la sélection restent en place. **Installer** ouvre un exemple d’ajout individuel depuis une archive.
3. Dans **Importer**, actionner **Supprimer les sources après copie vérifiée**. L’avertissement et la commande de validation changent ensemble. Les originaux sont conservés par défaut dans la maquette.
4. Dans **Éditeurs**, basculer entre les 8 éditeurs détectés et les 13 autres. **Playground** reprend le même exemple d’accessibilité. **Activité** regroupe la consommation, les appels et les raccourcis MCP.
5. Dans **07 · Accueil**, cliquer sur les compteurs pour accéder à **Activité**. Les trois raccourcis et le bouton de catalogue donnent accès aux versions, aux copies locales, à l’import et au catalogue.
6. La barre supérieure conserve **Accueil**, **Mes skills**, **Éditeurs** et **Playground**, suivis de la roue dentée. Le point, placé à gauche de Réduire, affiche l’état MCP au survol ou au focus clavier. La planche **08 b** montre l’infobulle. Le clic ouvre les réglages.
7. Dans les réglages, alterner entre **Serveur MCP** et **Mises à jour**. Le canal Stable ou Bêta, la vérification périodique, les liens d’extension et le guide des agents sont regroupés sur la planche **06 b**.
8. Le visuel **10** est le fond réel de l’installateur Velopack. Les lames débordent volontairement du cadre du motif. La planche **11** présente le bouton GitHub des extensions Chrome et Firefox. La [maquette du site](skeel-site.ads) est séparée.

La sélection de langue propose sept options avec drapeaux. Pour les éditeurs, utiliser les [pictogrammes monochromes sur fond transparent](../public/editors/NOTICE.md). Les révisions et compteurs des maquettes illustrent le rendu. L’application interroge sa bibliothèque locale.

## Identité

La piste retenue est la variante 5 de la grille de neuf. Le symbole est un éventail de trois lames. Employer le [symbole vectoriel](skeel-symbol.svg) à côté du nom ou les signatures [claire](skeel-wordmark-white.svg) et [sombre](skeel-wordmark-black.svg) qui incluent déjà le lettrage. L’icône d’application existe en [SVG](skeel-icon.svg) et en [PNG de 256 px](skeel-icon-256.png). Pour la zone de notification, employer les exports [16 px](skeel-tray-16.png) et [32 px](skeel-tray-32.png).

La [version précédente](archive/avant-logo-5/skillmode-redesign.ads) reste disponible avec ses icônes pour comparaison.

## Décisions de conception

| Tâche | Règle retenue | Application dans Skeel |
| --- | --- | --- |
| Se repérer | [Linear · Hiérarchie de l’interface](https://linear.app/now/behind-the-latest-design-refresh) | Les commandes de la vue gardent une place fixe. Le volet utilise de petites icônes et les éléments inactifs restent en retrait. |
| Trouver et lire un skill | [Microsoft · List/details](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/list-details) | La liste et la lecture restent côte à côte. La sélection, le chemin du fichier et la commande de copie restent visibles. |
| Sélectionner des sources | [IBM Carbon · Data table](https://carbondesignsystem.com/components/data-table/usage/) | Les sources se déplient sur place. Une case intermédiaire signale un groupe partiellement sélectionné. La barre d’import indique la portée de l’action. |
| Configurer le premier lancement | [Apple · Onboarding](https://developer.apple.com/design/human-interface-guidelines/onboarding) | Quatre étapes avec retour et report. Le transfert des fichiers est présenté avec conservation des originaux. |
| Vérifier le serveur | [Zed · MCP](https://zed.dev/docs/ai/mcp) | Un point discret indique l’activité. Les libellés de connexion et d’installation restent lisibles sans interpréter la couleur. |

## Palette

| Variable Argos | Valeur | Usage |
| --- | --- | --- |
| `canvas` | `#0B0B0C` | Fond de travail |
| `rail` | `#111113` | Volet de travail, bloc de code, fond de l’icône |
| `panel` | `#151518` | Champ de recherche, ligne active du code, bouton secondaire |
| `selected` | `#1D1D21` | Sélection |
| `control` | `#222226` | Segment actif |
| `line` | `#232327` | Filets de 1 px |
| `stroke` | `#323238` | Contours de contrôles |
| `text` | `#F4F4F5` | Texte principal et fond de l’action principale |
| `ink` | `#09090B` | Texte sur fond clair |
| `secondary` | `#A1A1AA` | Légendes et descriptions |
| `quiet` | `#8E8E98` | Métadonnées secondaires |
| `muted` | `#63636B` | Filets graphiques et états inactifs |
| `active` | `#34D399` | Point de 6 px pour un état actif ou installé |
| `danger` | `#E56B6F` | Libellé et icône de suppression |

## Dimensions et typographie

- Fenêtre de référence de 1 200 × 760 px. Le volet de travail de 456 px prolonge la séparation du premier lancement. Marges de 40 px dans le volet. La zone de lecture occupe 608 px, entre deux marges de 68 px. Le premier lancement utilise 560 px et des marges de 92 px. Le Playground partage son éditeur et son résultat en deux zones de 630 et 570 px.
- Navigation horizontale de 76 px. Cibles de 64 px de haut, soulignement actif de 2 px, icônes de 16 à 20 px. Lignes de bibliothèque de 60 px espacées de 4 px. Recherche de 40 px, boutons de 36 à 40 px, interrupteur de 34 × 20 px. Espacements usuels de 4, 8, 12, 16, 24, 32 et 40 px.
- Rayons de 6 px pour les cases et les petits segments, 8 px pour les sélections et commandes courantes, 10 px pour les interrupteurs et 13 px pour les indicateurs de 26 px.
- Segoe UI 400 et 600. Métadonnées de 13 px, corps de 14 et 15 px, sections de 18 px, titres de panneaux de 22 px, titres de lecture de 28 px et compteurs de 72 px avec chiffres tabulaires.
- Consolas 400 et 700. Chemins de 13 à 15 px, code de 14 à 15 px avec interligne de 20 à 26 px. Un titre de script peut atteindre 18 px.
- Fondu de 160 ms pour une vue, de 110 ms pour le changement de sélection et glissement de 185 ms pendant la configuration.

## Compteur après import

Dans **Démarrage · 4 · Bilan**, la timeline Argos anime le nombre une fois. Le [rendu vidéo](skeel-apres-import.mp4) reproduit cette timeline à 30 images par seconde sur 2,8 s. Le [compteur animé](skeel-compteur.png) est aussi intégré au document pour la prévisualisation SVG. La timeline masque ce calque pendant son propre rendu.

- Pour l’exemple, les 12 fichiers `SKILL.md` représentent 20 160 tokens. La recherche et les instructions du seul skill retenu en représentent 1 920. La différence est de **18 240 tokens**, soit **90,5 %** de contexte en moins pour cette requête.
- À l’intégration, compter les fichiers effectivement importés et dédupliqués. Employer le même tokenizer pour les deux variantes. Inclure la réponse de recherche dans le coût de la variante filtrée. Indiquer le skill pris en exemple. Aucune économie n’est acquise du seul fait de l’import.
- Pour reproduire les 43 valeurs du compteur, poser `p = clamp((tempsMs - 200) / 1400, 0, 1)` puis `valeur = round(gain × (1 - (1 - p)³ × (1 + 2.25 × p)))`. La valeur finale est atteinte à 1,6 s. Le pourcentage apparaît de 1,28 à 1,64 s avec une translation de 5 px vers le haut.
- En cas de réduction des animations, afficher directement la valeur finale. Une technologie d’assistance doit annoncer le résultat une seule fois. Si le gain est nul ou négatif, présenter le coût comparé sans annoncer d’économie. En l’absence de skills importés, ouvrir la bibliothèque vide.
- La vue **Activité** illustre une période ultérieure indépendante. Pour 1 284 appels, elle compare 14 200 tokens consommés à un chargement intégral estimé à 427 000. Le gain estimé est de 412 800 tokens, soit 96,7 %. Distinguer une mesure fournie par le modèle, un comptage local et une estimation. Ne jamais ajouter le gain théorique du bilan au cumul d’activité.
