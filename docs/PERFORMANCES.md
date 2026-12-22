# Performances

Mesures du 22 décembre 2026, version 0.1.0, binaire `--release`. Ce sont des relevés, pas des objectifs.

**Machine** : Intel Core i7-1165G7, Ubuntu 26.04, GNOME Shell 50.1, Wayland, 1920×1080 à l'échelle 1,25.

## Résultats

| Mesure | Relevé | Visé |
| --- | --- | --- |
| Mémoire au repos, RSS | 13,7 Mo avant la première ouverture, 15,1 Mo après | < 30 Mo |
| Mémoire au repos, PSS | 9,7 puis 11,1 Mo | |
| Processeur au repos | 0,003 à 0,013 % d'un cœur | ≈ 0 % |
| Réveils au repos | 0,2 par seconde | aucun polling |
| Images produites au repos | une par changement de minute | aucune inutile |
| Première image envoyée | 38 à 54 ms (5 lancements) | quasi immédiat |
| Image d'animation, médiane | 0,11 à 0,25 ms ; ≈ 1 ms notch ouvert en 420 px | < 16,7 ms (60 i/s) |
| Image d'animation, maximum | 1,5 ms | < 16,7 ms |
| Préparation de la vue ouverte | 2,5 à 4,5 ms, une fois par changement | |
| Taille du binaire | 10 Mo | |

Mémoire, processeur, réveils et démarrage viennent du vrai bureau, avec le vrai Spotify et la vraie base TekBoard. Les temps d'image viennent de la session isolée de `scripts/essai.py`.

## Ce qui dépasse

- **Premier caractère absent de la police** (un titre japonais, par exemple) : 59 à 78 ms, une seule fois, le temps de chercher une police de secours. Quelques images sont perdues à ce moment-là.
- **Première ouverture** : environ 9,5 ms, le temps de charger les icônes d'applications.
- **Activité des autres applications** : Nacre se réveille quand le lecteur ou TekBoard émet quelque chose. Deux relevés le montrent, avec Spotify actif :
  - une minute au repos à 5,5 réveils par seconde et 0,13 % d'un cœur. La cause exacte n'a pas été isolée et le cas ne s'est pas reproduit. Depuis, une rafale d'écritures de TekBoard ne réveille plus Nacre qu'une fois ;
  - 12 secondes notch ouvert à 24 réveils par seconde et 0,53 % d'un cœur, pendant un passage de lecture à pause. Ouvert et en pause, un tracé de 10 secondes ne montre aucun réveil.

## Pas mesuré

- La fluidité perçue à l'écran : les temps ci-dessus sont ceux du dessin par Nacre, pas ceux de la composition par Mutter.
- Le coût de l'extension dans le processus de GNOME Shell.
- L'autonomie sur batterie, et une journée entière d'utilisation.
- Les écrans 4K et les fréquences supérieures à 60 Hz.

## Refaire les mesures

```sh
python3 scripts/mesures.py 60                    # mémoire, processeur, réveils du Nacre en cours
NACRE_STATS=1 nacre                              # temps de chaque image et délai de la première
python3 scripts/essai.py target/captures         # session isolée ; temps d'image dans target/captures/shell.log
```

`mesures.py` lit le temps processeur dans `schedstat`, à la nanoseconde, car les tics de 10 ms de `/proc/<pid>/stat` sont trop grossiers ici.

## D'où vient le résultat

- Une vue est peinte une fois ; une animation ne recompose que la coque et deux calques. Ce chemin, d'abord fait avec un masque `tiny-skia`, montait à 23 ms par image sur une machine chargée. Écrit à la main, il reste sous 2 ms.
- Une seule échéance programmée à la fois, et aucune quand rien n'est prévu.
- L'heure suit une horloge système alignée sur la minute.
- La mémoire libérée est rendue au système après chaque lecture de TekBoard.
