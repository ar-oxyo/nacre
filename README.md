<p align="center"><img src="docs/images/icone.svg" width="96" alt="" /></p>

<h1 align="center">Nacre</h1>

<p align="center">Un notch pour GNOME, natif Wayland, écrit en Rust.<br/>Au repos, l'heure et rien d'autre. Il s'élargit un instant quand quelque chose change, et s'ouvre au survol.</p>

<p align="center"><a href="https://github.com/ar-oxyo/nacre/releases/latest"><b>Télécharger la dernière version</b></a> · <a href="docs/CONFIGURATION.md">Configuration</a> · <a href="CHANGELOG.md">Nouveautés</a></p>

> **Projet personnel, non officiel.** Nacre est développé seul par Thibault Eininger. Il n'est ni produit, ni validé, ni soutenu par le projet GNOME.

![Nacre déployé](docs/images/ouvert.png)

*Captures faites dans une session de test, avec des données fictives.*

## Ce qu'il montre

- **Au repos** : l'heure, la pochette si de la musique joue, le prochain événement quand il approche.
- **Un instant** : nouveau morceau, volume, luminosité, batterie, notification.
- **Ouvert** : lecteur avec progression cliquable, agenda, TekBoard, Syncline, modules tiers, applications.

Un bloc sans donnée disparaît. Nacre n'affiche jamais une valeur qu'il n'a pas pu lire.

| Au repos, puis un instant | Thème Craie |
| --- | --- |
| ![L'heure seule, avec de la musique, nouveau morceau, volume, notification](docs/images/ponctuel.png) | ![Nacre déployé, en thème clair](docs/images/craie.png) |

## Prérequis

GNOME Shell 50 sous Wayland, en x86_64 avec la glibc 2.43 pour l'archive précompilée. Rust 1.89 ou plus récent pour compiler soi-même. Développé et essayé sur Ubuntu 26.04 seulement.

## Installer

Télécharger `nacre-<version>-x86_64-linux.tar.gz` depuis la [dernière version](https://github.com/ar-oxyo/nacre/releases/latest), puis :

```sh
tar xf nacre-*-x86_64-linux.tar.gz
cd nacre-*-x86_64-linux
./scripts/install.sh
```

Depuis les sources, la même commande dans le dossier du dépôt compile d'abord le binaire. Pour vérifier le téléchargement : `sha256sum -c SHA256SUMS`.

Le script copie dans `~/.local`, sans `sudo`, et **n'active rien**. Se déconnecter puis se reconnecter, pour que GNOME découvre l'extension, puis :

```sh
gnome-extensions enable nacre@ar-oxyo.github.io
```

Quitter d'abord tout autre notch placé au centre de la barre.

`./scripts/uninstall.sh` retire tout sauf la configuration ; `--purge` la retire aussi. Désactiver l'extension suffit à retrouver la barre de GNOME intacte.

## Utiliser

| Geste | Effet |
| --- | --- |
| Survol ou clic | Ouvrir |
| Clic du milieu | Lecture ou pause |
| Molette | Volume |
| Clic sur la date | Calendrier de GNOME |
| `nacre toggle` | Ouvrir ou fermer, à associer à un raccourci clavier |
| `nacre check` | Vérifier la configuration et l'accès à TekBoard |

Tout se règle dans `~/.config/nacre/config.toml`, relu à chaque enregistrement : [configuration](docs/CONFIGURATION.md).

## Intégrations

| Application | Ce que Nacre utilise |
| --- | --- |
| Lecteurs de musique | MPRIS, l'interface standard de Spotify, Firefox, VLC… |
| **TekBoard** | Sa base locale, en lecture seule : prochain cours, prochain rendu, logtime |
| **Syncline** | Savoir si elle tourne et l'ouvrir. Les paroles restent dans Syncline |
| Vos programmes | Une [API D-Bus](docs/MODULES.md), avec un [exemple](examples/module.py) |

TekBoard et Syncline n'ont pas d'API pour les applications tierces. Nacre s'en tient à ce qui existe. Si le schéma de TekBoard change, le bloc se masque au lieu d'afficher des valeurs douteuses.

## Performances

Mesurées, pas visées : voir [PERFORMANCES.md](docs/PERFORMANCES.md) pour la méthode, le détail et les limites.

| | Relevé |
| --- | --- |
| Mémoire au repos (RSS) | 14 à 15 Mo |
| Processeur au repos | 0,003 à 0,013 % d'un cœur |
| Première image | 38 à 54 ms |
| Dessin d'une image d'animation | 1,5 ms au plus |

## Comment ça marche

GNOME ne laisse pas une application se placer au-dessus de la barre. Une petite extension lance donc le binaire, pose sa fenêtre et lui transmet ce que le Shell sait déjà : volume, luminosité, notifications, agenda. Tout le reste est en Rust : rendu, état, animations, musique, modules.

```
extension/       placement et pont avec GNOME Shell
src/ui/          dessin, texte, animation, vues
src/services/    MPRIS, batterie, pochettes, pont Shell
src/modules/     TekBoard, Syncline, modules tiers
src/api.rs       API D-Bus publique
```

Les choix sont expliqués dans les [décisions d'architecture](docs/adr/README.md).

## Vie privée

Une seule requête réseau existe : le téléchargement des pochettes `https` annoncées par le lecteur. `remote_art = false` la coupe. Aucune télémétrie.

## Limites connues

- Pas de lecteur d'écran : l'interface n'expose pas d'arbre d'accessibilité.
- Les boutons d'action d'une notification (« Répondre »…) n'apparaissent pas dans Nacre ; ils restent dans le centre de notifications. `replace_banners = false` garde les bannières de GNOME.
- Écran principal uniquement.
- GNOME 50 uniquement : l'extension s'appuie sur des fonctions internes du Shell, à revérifier à chaque version.

## Développer

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --profile essai                # compilation rapide
NACRE_BIN=target/essai/nacre python3 scripts/essai.py target/captures
```

La dernière commande lance un GNOME Shell isolé et invisible, avec un faux lecteur et de fausses données. Elle vérifie placement, clics, plein écran, plantage et désactivation, sans toucher à la session en cours.

## Licence

[GPL-3.0](LICENSE)
