# 0001 · Un client Wayland en Rust, posé par une petite extension GNOME

**Statut** : acceptée, décembre 2026.

## Contexte

Sous GNOME/Wayland, une application ne choisit ni sa position ni son rang. Le protocole prévu pour cela, `wlr-layer-shell`, n'est pas implémenté par Mutter. Trois voies restent :

1. **Tout en extension GNOME.** Intégration parfaite, mais du JavaScript exécuté dans le processus du Shell : une erreur ou un dessin lent touche tout le bureau.
2. **Fenêtre X11 par XWayland**, comme le notch précédent. Le placement marche, mais il faut quand même une extension pour passer au-dessus de la barre, et le rendu dépend de XWayland aux échelles fractionnaires.
3. **Client Wayland natif et extension mince.** Mutter fournit `Meta.WaylandClient` et `Window.set_type` ; l'extension DING d'Ubuntu s'en sert déjà pour les icônes du bureau.

## Décision

La troisième. L'extension lance le binaire, reconnaît sa fenêtre avec `owns_window`, lui donne le type `DOCK` et la place dans `top_window_group`. Le reste (rendu, état, réglages, modules) est en Rust, dans un autre processus.

La surface garde une taille fixe et transparente ; sa région d'entrée suit la coque dessinée. Déployer le notch ne demande donc aucun redimensionnement au compositeur.

## Conséquences

- Un plantage de Nacre ne touche pas le Shell ; l'extension le relance, trois fois par minute au plus.
- L'extension utilise quelques méthodes privées du Shell (`_showOsdWindow`, `_onNotificationRequestBanner`, `_eventSource`). `metadata.json` n'annonce que GNOME 50 : chaque version majeure doit être vérifiée avec `scripts/essai.py`.
- Nacre s'arrête sur l'écran de verrouillage, comme toute extension ordinaire. Rien de personnel n'y paraît.
