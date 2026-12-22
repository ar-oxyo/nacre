# 0005 · TekBoard lu dans sa base, Syncline par ce qu'elle expose vraiment

**Statut** : acceptée, décembre 2026.

## Contexte

Lecture des deux dépôts, le 22 décembre 2026 :

- **TekBoard** n'a pas d'API pour les autres applications. Son socket interne est réservé aux exécutions de Claude Code qu'elle lance, avec un jeton par exécution. Restent `tekboard --page <page>`, transmis à l'instance ouverte, et sa base SQLite.
- **Syncline** n'a ni service D-Bus ni socket. Restent son instance unique, que l'on rouvre en la relançant, et le fait qu'elle suive Spotify par MPRIS.

## Décision

**TekBoard** : lecture seule de `tekboard.db`, sur modification du fichier (inotify), avec les règles de TekBoard elle-même. Nacre n'écrit rien, ne contacte jamais MY Epitech, et n'affiche pas une donnée absente ou refusée. Un schéma antérieur à la version 26 est ignoré.

**Syncline** : une ligne qui l'ouvre et dit si elle tourne. Les contrôles agissent sur le lecteur, que Syncline suit.

## Conséquences

- Un changement de schéma de TekBoard peut masquer ces lignes sans prévenir. Une base plus récente est acceptée tant que les colonnes lues existent.
- Les données ont l'âge de la dernière synchronisation de TekBoard.
- La bonne suite est que TekBoard publie elle-même par l'[API](../MODULES.md) : le module intégré pourra alors disparaître. Aucun des deux dépôts n'a été modifié.
