# 0004 · API D-Bus déclarative, modules déclarés dans la configuration

**Statut** : acceptée, décembre 2026.

## Contexte

D'autres applications doivent pouvoir afficher quelque chose, sans que Nacre exécute leur code ni leur fasse confiance.

## Décision

- **D-Bus** : présent partout, introspectable, utilisable depuis tout langage et depuis un script.
- **Des données, pas du code** : un module publie une à trois lignes (icône, titre, détail, progression). Nacre décide de la mise en page.
- **Refus par défaut** : un module absent de `config.toml` est rejeté. `notify` est une autorisation séparée.
- **Validation** : taille, nombre de lignes, icônes, caractères de contrôle, durée de vie et débit sont bornés avant affichage.
- **L'application ouverte au clic est choisie dans la configuration**, jamais par le module.

## Limite assumée

Sur le bus de session, tous les programmes de l'utilisateur se valent : un programme malveillant peut publier sous le nom d'un module autorisé. Le pire résultat est un texte trompeur, borné. Le pont interne, lui, n'accepte que le processus qui possède `org.gnome.Shell`.
