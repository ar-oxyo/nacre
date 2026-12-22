# Configuration

`~/.config/nacre/config.toml` est créé au premier lancement, avec toutes les options commentées. Il est relu à chaque enregistrement. Une faute de frappe est refusée et signalée dans le journal ; l'ancienne configuration reste en place. `nacre check` vérifie le fichier.

Le fichier complet et ses valeurs par défaut : [`examples/config.toml`](../examples/config.toml).

## Ce qu'on change le plus souvent

**Position.** `position` place le notch à gauche, au centre ou à droite de l'écran principal ; `offset` le décale.

```toml
[notch]
position = "center"
offset = -200
```

**Ouvrir au clic seulement.**

```toml
[behavior]
hover = "none"
```

**Lecture et pause d'un clic, ouverture au survol.**

```toml
[behavior]
click = "play-pause"
```

**Applications.** Par défaut, les favoris du dock.

```toml
[apps]
list = ["TekBoard.desktop", "syncline.desktop", "org.gnome.Nautilus.desktop"]
```

**Thème clair.** `encre` est la variante aux gris neutres.

```toml
[theme]
name = "craie"
```

![Thème craie](images/craie.png)

**Garder les bannières de GNOME.** `replace_banners = false` affiche les deux ; `enabled = false` ne garde que GNOME.

```toml
[notifications]
enabled = false
```

**Aucun accès réseau.** Les pochettes `https` sont la seule requête réseau de Nacre.

```toml
[media]
remote_art = false
```

**Une application ignorée.** `ignore` prend le nom affiché pour les notifications, et la fin du nom MPRIS pour les lecteurs (`firefox` pour `org.mpris.MediaPlayer2.firefox.instance_1`). Pour un lecteur, la règle s'applique à son prochain changement d'état.

## Ouvrir au clavier

Dans Paramètres › Clavier › Raccourcis personnalisés, associer une touche à :

```
nacre toggle
```

## Bornes

Les valeurs extrêmes sont ramenées dans une plage utilisable : largeur de 320 à 560, hauteur de 24 à 48, animation de 80 à 800 ms, neuf applications au plus.
