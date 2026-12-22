# 0003 · Volume, luminosité, agenda et notifications viennent du Shell

**Statut** : acceptée, décembre 2026.

## Contexte

GNOME Shell possède déjà un client PulseAudio, le gestionnaire de luminosité, l'agenda d'Evolution et le service de notifications. Un seul programme peut posséder `org.freedesktop.Notifications`, et sous GNOME c'est le Shell.

## Décision

L'extension transmet ce que le Shell sait déjà : OSD, notifications, agenda, applications. Le binaire n'ouvre lui-même que MPRIS et UPower, qui sont des API publiques et stables.

Nacre affiche le volume au moment exact où GNOME afficherait son OSD, à la place de celui-ci. Les notifications critiques, le plein écran, « Ne pas déranger » et les autres écrans gardent le comportement de GNOME.

## Conséquences

- Aucune donnée n'est lue deux fois, aucun service n'est sondé.
- Une notification remplacée n'a plus ses boutons d'action dans la bannière. Elle reste entière dans la liste de GNOME ; `replace_banners = false` rend les bannières.
