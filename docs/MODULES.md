# Écrire un module

Un module est n'importe quel programme qui publie quelques lignes sur le bus D-Bus de session. Nacre s'occupe de l'affichage.

## 1. L'autoriser

Dans `~/.config/nacre/config.toml` :

```toml
[modules.external.sauvegarde]
enabled = true
notify = true                     # facultatif : informations ponctuelles
app = "org.gnome.DejaDup.desktop" # facultatif : application ouverte au clic
```

Sans cette déclaration, tout est refusé. `enabled = false` retire le module aussitôt.

## 2. Publier

| | |
| --- | --- |
| Nom | `io.github.ar_oxyo.Nacre` |
| Chemin | `/io/github/ar_oxyo/Nacre1` |
| Interface | `io.github.ar_oxyo.Nacre1` |

```sh
busctl --user call io.github.ar_oxyo.Nacre /io/github/ar_oxyo/Nacre1 \
  io.github.ar_oxyo.Nacre1 Publish ss sauvegarde \
  '{"rows":[{"icon":"download","title":"Sauvegarde","detail":"72 %","progress":0.72}],"ttl":600}'
```

| Membre | Rôle |
| --- | --- |
| `Publish(s module, s json)` | Remplace les lignes du module |
| `Withdraw(s module)` | Retire ses lignes |
| `Notify(s module, s titre, s texte)` | Information ponctuelle, si `notify = true` |
| `Toggle()` | Ouvre ou ferme le notch |
| `ActionInvoked(s module, s action)` | Signal : une ligne a été cliquée. L'action vaut `notification` pour une information ponctuelle |
| `Version` | Propriété |

### Contenu

| Champ | Règle |
| --- | --- |
| `rows` | 1 à 3 lignes |
| `rows[].title` | Obligatoire, coupé à 80 caractères |
| `rows[].detail` | Facultatif, à droite, coupé à 32 caractères |
| `rows[].icon` | Facultatif, dans la liste ci-dessous |
| `rows[].progress` | Facultatif, de 0 à 1 |
| `rows[].action` | Facultatif, 1 à 40 caractères parmi `a-z A-Z 0-9 - _`. Rend la ligne cliquable |
| `ttl` | Durée de vie en secondes, de 1 à 86 400 ; 3 600 par défaut |

Icônes : `alert`, `battery`, `bell`, `bolt`, `calendar`, `check`, `clock`, `code`, `course`, `deadline`, `dot`, `download`, `keyboard`, `lyrics`, `mail`, `microphone`, `muted`, `next`, `note`, `pause`, `play`, `previous`, `sun`, `volume`.

Un champ inconnu est une erreur. Un message fait 8 Kio au plus. Au-delà de 5 messages d'affilée, le débit est limité à 4 par seconde.

| Erreur D-Bus | Cause |
| --- | --- |
| `AccessDenied` | Module non déclaré, désactivé, ou sans `notify` |
| `InvalidArgs` | Contenu invalide ; le message dit pourquoi |
| `LimitsExceeded` | Trop de messages |

Publiez quand quelque chose change, pas à intervalle fixe. Un exemple complet est dans [`examples/module.py`](../examples/module.py).

## Ajouter un module intégré

Un module intégré est une fonction Rust qui rend une `Card` (`src/state.rs`), sans rien dessiner. `src/modules/syncline.rs` est le plus court. Il faut aussi une section dans `src/config.rs` et `examples/config.toml`, puis un appel dans `App::refresh_cards`.

## Pour TekBoard et Syncline

Rien de ceci n'existe encore dans ces applications :

- **TekBoard** pourrait publier prochain cours, rendu et logtime après chaque synchronisation, et écouter `ActionInvoked`. Nacre n'aurait plus à lire sa base.
- **Syncline** pourrait publier son état réel (paroles trouvées ou non, décalage) et recevoir « afficher les paroles », là où Nacre ne sait aujourd'hui que l'ouvrir.
