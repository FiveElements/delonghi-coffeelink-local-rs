# De'Longhi LAN Server — Rust

[![CI](https://github.com/FiveElements/delonghi-coffeelink-local-rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/FiveElements/delonghi-coffeelink-local-rs/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/FiveElements/delonghi-coffeelink-local-rs?label=release)](https://github.com/FiveElements/delonghi-coffeelink-local-rs/releases/latest)
[![Licence GPL-3.0](https://img.shields.io/github/license/FiveElements/delonghi-coffeelink-local-rs?label=licence)](LICENSE)

Portage en Rust de [delonghi-coffeelink-local](https://github.com/FiveElements/delonghi-coffeelink-local) :
piloter une machine à café De'Longhi ECAM (gamme *Coffee Link*) en local, sans cloud.

> **État : prototype.** Essayé en **lecture** sur une vraie machine : session LAN, état, compteurs et
> profils de grains. Les préparations, l'arrêt et les écritures (grains, profils, recettes de la
> machine, réglages) n'ont été essayés que sur une machine simulée. `COFFEELINK_COMMANDES=false`
> interdit tout ce qui agirait sur la machine.

> Projet personnel d'interopérabilité, sans aucun lien avec De'Longhi. « De'Longhi », « Coffee
> Link » et « Ayla » appartiennent à leurs détenteurs respectifs.

## Essayer le prototype

Il faut Rust (la version est fixée par `rust-toolchain.toml`) et Node.js pour construire l'interface.

```sh
cd app
cp .env.example .env        # puis renseigner COFFEELINK_SERVER_IP
cargo run -- key:generate
npm ci && npm run build
cargo run                   # interface sur http://localhost:8000
```

**Arrêter d'abord le serveur Node.js** : la machine ne garde qu'un seul interlocuteur local. Rien ne
lui est envoyé avant d'avoir lancé l'écoute depuis l'interface ; elle s'arrête seule après 5 minutes.
La machine doit pouvoir joindre ce poste sur le port 3000 (pare-feu).

### Déclarer la machine

La page **Machines** ajoute, nomme, configure et retire les machines, sans redémarrer. Pour chacune :
donner son adresse sur le réseau local, puis récupérer sa clé LAN avec le compte De'Longhi de son
propriétaire. C'est le seul moment où ce serveur sort du réseau local, et seulement sur demande ; le
mot de passe n'est jamais enregistré. La mémorisation de la session du compte est facultative.

La récupération de la clé n'a été essayée que contre de faux services.

### Sans machine

`npm run simulateur`, dans `app/`, démarre le serveur face à une machine simulée, sur http://127.0.0.1:8300.
Rien ne sort de ce poste ; la base reste en mémoire.

### Avec Docker

Créer `.env.docker` à la racine (jamais commité : c'est un secret) :

```ini
# base64: suivi de la sortie de `openssl rand -base64 32`
APP_KEY=base64:…
# Adresse de l'hôte, joignable depuis la machine
COFFEELINK_SERVER_IP=192.168.x.x
# Docker Desktop masque l'adresse de la machine : celle à indiquer est dans le journal (« refusée depuis … »).
# Toute connexion au port 3000 passe alors ce filtre ; la clé LAN reste exigée.
MACHINE_SOURCE_IP=172.18.0.1
```

`MACHINE_IP`, `LANIP_KEY` et `LANIP_KEY_ID` peuvent s'y ajouter : ils l'emportent alors sur la page
Machines pour la première machine. Puis :

```sh
docker compose up -d            # interface sur http://localhost:8000, réservée à ce poste
docker compose logs -f
docker compose down             # la base reste dans le volume delonghi-coffeelink-rs-data
```

Le pare-feu de l'hôte doit laisser la machine joindre le port 3000. `docker compose build` remplace
l'image publiée par une image construite ici.

Le conteneur est « healthy » quand `/api/health` rend 200 : port des machines ouvert, base lisible,
enregistrement en marche. Une machine éteinte ou absente n'y change rien. Sinon il rend 503 et dit
lequel des trois manque ; `docker compose logs` donne la cause. Un port déjà pris est réessayé toutes
les 5 secondes. `/up` dit seulement que le processus répond.

### Mettre à jour, et revenir en arrière

`docker-compose.yml` désigne une version numérotée : la changer (`git pull`, ou à la main), puis
`docker compose pull && docker compose up -d`. La page Système dit quelle version tourne.

Au premier démarrage d'une autre version, la base est copiée dans `sauvegardes/`, à côté d'elle et donc
dans le même volume : `lan-server-<date UTC>-v<version précédente>.db`, ou `-inconnue.db` si rien ne dit
laquelle a servi. Les cinq dernières copies sont gardées. Une copie impossible est écrite en erreur dans
le journal, sans empêcher le démarrage. Ces copies contiennent les clés LAN, et ne protègent pas de la
perte du volume.

Pour restaurer, serveur arrêté :

```sh
docker compose stop
docker compose run --rm --no-deps coffeelink ls -l /data/sauvegardes
docker compose run --rm --no-deps coffeelink bash -ec '
  copie=/data/sauvegardes/<copie choisie>.db
  test -f "$copie"
  ecartee=/data/ecartee-$(date +%Y%m%d-%H%M%S)
  mkdir "$ecartee" && mv /data/lan-server.db* "$ecartee"/
  cp -p "$copie" /data/lan-server.db'
```

L'ancienne base est écartée avec ses fichiers `-wal` et `-shm` : laissés en place, ils abîmeraient la base
restaurée. Remettre ensuite dans `docker-compose.yml` la version que porte le nom de la copie, puis
`docker compose up -d`. Sans Docker, faire de même dans le dossier de la base (`app/data` par défaut).

### Brancher un assistant (MCP)

La page « Accès MCP » crée des jetons et montre la commande à lancer pour Claude Code :

```sh
claude mcp add --transport http delonghi http://<serveur>:8000/mcp --header "Authorization: Bearer <jeton>"
```

Un jeton n'est affiché qu'à sa création ; la base n'en garde que l'empreinte. Il ne donne que les
portées cochées : la lecture ne déclenche rien sur la machine, l'action peut préparer une boisson.
Le point d'accès est toujours ouvert, mais refuse tout sans jeton valide : pour le couper, révoquer
les jetons. `COFFEELINK_COMMANDES=false` y interdit aussi toute commande à la machine.

### Reprendre la base de la version Node.js

Le schéma est le même (v4). Travailler sur une **copie**, faite avec `VACUUM INTO` (copier le seul
fichier `.db` perdrait les dernières écritures), et l'indiquer dans `DATABASE_FILE`. Une base plus
ancienne est refusée : la démarrer d'abord une fois avec la version Node.js à jour.

`node scripts/verif-base.mjs <version Node.js> [base]` vérifie qu'un aller-retour ne perd rien.

## Intégration continue et releases

- **CI** (`.github/workflows/ci.yml`) : format, clippy et tests Rust, contrôles et build de l'interface
  (`scripts/verifier.sh`, à lancer aussi avant de pousser), puis
  image Docker démarrée et interrogée (`scripts/essai-image.sh`). Depuis `main`, l'image essayée est publiée
  sous `ghcr.io/fiveelements/delonghi-coffeelink-local-rs:edge` et `:sha-<commit court>`.
- **Dependabot** (`dependabot-fusion.yml`) : une PR dont toute la CI est verte, à jour avec `main`, est
  fusionnée d'office, versions majeures comprises. Une PR rouge attend quelqu'un.
- **Release** (`release.yml`) : mettre à jour `version` dans `Cargo.toml` et l'image de `docker-compose.yml`, puis
  `git tag -a v0.2.0 -m "…" && git push origin v0.2.0`. L'image amd64 + arm64 est publiée sous
  `0.2.0`, `0.2` et `latest`, avec une release GitHub. Une étiquette qui ne porte pas la version de
  `Cargo.toml`, ou que `docker-compose.yml` ne désigne pas, est refusée.

Tant que le paquet n'est pas rendu public sur GitHub, tirer l'image demande `docker login ghcr.io` avec un
jeton `read:packages`.

## Pas encore porté

Présent dans la version Node.js, absent ici : le multiplexeur qui laisse les applications officielles
passer par ce serveur, l'import des photos de grains depuis le compte, la recherche de mises à jour de
la machine, et les écritures de noms et de grains sur la génération Striker.

## Architecture

| Composant | Rôle |
|---|---|
| `crates/coffeelink-core` | protocole ECAM, session LAN Ayla, ordonnanceur des demandes — pur, sans entrée/sortie |
| `crates/coffeelink-runtime` | port d'écoute commun, état et session de chaque machine, journal |
| `crates/coffeelink-store` | base SQLite avec [Diesel](https://diesel.rs), au schéma v4 de la version Node.js |
| `app` | interface et API : [Laravel Rust](https://laravel.com/rust), Inertia, React et [Astryx](https://github.com/meta/astryx) |

En LAN mode, c'est la **machine** qui se connecte au serveur. Elle dispose de son propre port
d'écoute, séparé de celui de l'interface.

## Sécurité

Comme la version Node.js, l'interface n'a pas d'authentification : ne pas l'exposer sur Internet. Seul
`/mcp` exige un jeton, que l'interface permet à tout le réseau local de créer.
Le fichier `app/.env`, la base et ses sauvegardes contiennent les clés LAN : les traiter comme des fichiers de mots de passe.

## Licence

[GNU GPL v3](LICENSE) (`GPL-3.0-only`).
