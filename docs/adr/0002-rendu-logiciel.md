# 0002 · Rendu logiciel, sans GTK ni GPU

**Statut** : acceptée, décembre 2026.

## Contexte

Le notch est petit, presque toujours immobile, et vise moins de 30 Mo au repos.

| Solution | Pour | Contre |
| --- | --- | --- |
| GTK 4 | Accessibilité, thèmes, texte | Contexte GPU et bibliothèques chargés en permanence pour une image fixe |
| iced, Slint, egui (wgpu ou GL) | Confort d'écriture | Même coût de contexte GPU ; modèles pensés pour des fenêtres ordinaires |
| Cairo et Pango | Texte excellent | Dépendances C et paquets de développement |
| **tiny-skia, cosmic-text, `wl_shm`** | Tout en Rust, aucun contexte GPU | Il faut écrire mise en page et zones cliquables |

Nous n'avons pas mesuré les solutions écartées : le choix repose sur ce qu'elles chargent, pas sur un banc comparatif.

## Décision

`smithay-client-toolkit` pour Wayland, `tiny-skia` pour les formes, `cosmic-text` pour le texte, `resvg` pour les icônes.

Chaque vue est peinte une fois dans un calque. Une animation ne fait que déformer la coque et fondre deux calques. Sans changement, aucune image n'est produite et aucun rappel n'est demandé au compositeur.

Une seule famille de police est chargée. Une police de secours n'est cherchée que si un caractère manque.

## Conséquences

- Les coûts réels sont dans [PERFORMANCES.md](../PERFORMANCES.md).
- **Pas d'accessibilité par lecteur d'écran** : il n'y a pas d'arbre AT-SPI. C'est la principale dette de ce choix.
- Une interface beaucoup plus grande remettrait la décision en cause.
