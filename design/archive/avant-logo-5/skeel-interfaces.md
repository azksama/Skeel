# Skeel · Repères d’intégration

Lancer la prévisualisation Argos sur **Démarrage · 1 · Langue**. La roue dentée de chaque écran principal ramène au début du parcours. Les liens permettent de parcourir les vues. Les données, les états des commandes et les résultats des opérations sont des exemples.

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
| `rail` | `#111113` | Volet, champ de recherche, barre fixe |
| `panel` | `#151518` | Ligne active de l’éditeur, bouton secondaire |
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

- Fenêtre de référence de 1 200 × 760 px. Volet de 220 px, barre supérieure de 60 px, marges de contenu de 32 px.
- Navigation de 34 px avec 4 px entre les commandes, icônes de 16 px. Boutons de 32 px pour les outils, de 36 px pour les validations. Interrupteur de 34 × 20 px.
- Rayons de 6 px pour les boutons et sélections, de 8 px pour les groupes et champs larges, de 10 px pour les interrupteurs et de 13 px pour les indicateurs.
- Segoe UI 400 et 600. Corps de 14 à 15 px, métadonnées de 13 px, titres de vue de 18 px, titre de lecture de 22 px, accueil de 28 px.
- Consolas 400 et 700. Chemins de 12 à 14 px, code de 15 px avec interligne de 25 px, compteurs de 18 px. Utiliser des chiffres tabulaires.
- Transition par fondu de 150 à 180 ms pour les vues et glissement de 185 ms dans le parcours initial. Prévoir une transition immédiate si la réduction des animations est demandée.

## Vérifications à conserver

- L’exemple du tableau de bord compare 14 200 tokens consommés à 427 000 pour un chargement complet. La différence est de 412 800 tokens, soit 96,7 %. Les deux premières des 60 divisions représentent les 3,3 % consommés. Dans l’application, distinguer explicitement les estimations des mesures du fournisseur.
- Le premier import présente la suppression désactivée. La vue Import Auto illustre le choix inverse avec son avertissement. Dans l’application, conserver le choix de la personne entre ces vues.
- Le prototype illustre le parcours en français et le choix de l’anglais. La prévisualisation ne modifie aucun fichier ou serveur MCP.
