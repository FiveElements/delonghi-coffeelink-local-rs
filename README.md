# De'Longhi LAN Server — Rust

Portage en Rust de [delonghi-coffeelink-local](https://github.com/FiveElements/delonghi-coffeelink-local) :
piloter une machine à café De'Longhi ECAM (gamme *Coffee Link*) en local, sans cloud.

> **État : en cours de démarrage.** Rien n'est encore utilisable ici. Pour piloter une machine,
> utiliser la version Node.js ci-dessus.

> Projet personnel d'interopérabilité, sans aucun lien avec De'Longhi. « De'Longhi », « Coffee
> Link » et « Ayla » appartiennent à leurs détenteurs respectifs.

## Architecture prévue

| Composant | Rôle |
|---|---|
| `crates/coffeelink-core` | protocole ECAM, session LAN Ayla, ordonnanceur — pur, sans entrée/sortie |
| `crates/coffeelink-runtime` | état des machines, port d'écoute de la machine, SQLite, journal |
| `app` | interface et API : [Laravel Rust](https://laravel.com/rust), Inertia et React |

En LAN mode, c'est la **machine** qui se connecte au serveur. Elle dispose de son propre port
d'écoute, séparé de celui de l'interface.

## Sécurité

Comme la version Node.js, ce serveur n'aura pas d'authentification : ne pas l'exposer sur Internet.
La base contiendra les clés LAN des machines et doit être traitée comme un fichier de mots de passe.

## Licence

[GNU GPL v3](LICENSE) (`GPL-3.0-only`).
