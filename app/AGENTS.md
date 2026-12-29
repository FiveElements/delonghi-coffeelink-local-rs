# De'Longhi LAN Server — application

Application Laravel for Rust (Inertia + React + TypeScript + Astryx). Elle reste mince : le protocole
est dans `../crates/coffeelink-core`, l'état et le port de la machine dans `../crates/coffeelink-runtime`, la base SQLite (Diesel) dans `../crates/coffeelink-store`.
Pas d'ORM Laravel, d'authentification, de file d'attente ni de Tailwind à ce stade.

## Règles du projet

- La machine ne garde qu'**un seul** interlocuteur local : ne jamais lancer l'écoute pendant que le
  serveur Node.js la pilote.
- **Commandes actives par défaut** : tout ce qui agit sur la machine est un `Genre::Commande`, refusé
  avec `COFFEELINK_COMMANDES=false`. Une commande servie n'est jamais renvoyée d'office ; un arrêt
  passe devant tout le reste.
- Ne jamais écrire une clé LAN, un mot de passe ou un jeton de compte dans un journal, une réponse
  HTTP, un test ou un commit.
- La **base** dit quelles machines existent. Toute modification passe par `Parc::modifier`, qui écrit,
  relit la liste et la donne à `Runtime::synchroniser`. Changer l'adresse ou la clé remplace la
  machine : ses demandes sont annulées, elles ne partent jamais vers la nouvelle.
- Le schéma SQLite reste **v4** tant qu'un retour à la version Node.js doit rester possible. Diesel est
  synchrone : jamais d'écriture sous le verrou d'une session.
- L'API n'a pas d'authentification : ne pas ouvrir CORS, ne pas retirer `garde_navigateur`.
- `laravel-rust` est épinglé (version bêta) ; une montée de version se fait volontairement.

## Organisation

- `src/app.rs` — configuration, routage, middlewares, ouverture du port de la machine.
- `src/config/` — réglages lus dans l'environnement (voir `.env.example`).
- `src/enregistrement.rs` — range en base, dans son propre fil, ce que le runtime dépose.
- `src/parc.rs` — machines de la base, réglages imposés par l'environnement ; `src/cloud.rs` — compte
  De'Longhi, pour la seule clé LAN.
- `src/version.rs` — version et commit ; `src/http/handlers/sante.rs` — `/api/health`, lu par Docker : une machine
  injoignable n'y rend jamais 503. La copie de la base avant mise à jour est dans `coffeelink-store` (`sauvegarde.rs`).
- `src/http/` — handlers et middlewares ; `src/routes/` — `web.rs`, `api.rs`.
- `resources/js/pages/` — pages Inertia ; `resources/js/etat.ts` — état reçu par SSE ;
  `resources/js/compteurs.ts` — compteurs relus dans la base ; `resources/js/boissons.ts` et
  `resources/js/boissons/` — boissons, recettes et suivi d'une préparation.
- `src/compteurs.rs`, `resources/js/statistiques/` — compteurs numérotés, nommés et mesures des grains ;
  `src/http/handlers/systeme.rs`, `resources/js/systeme/` — fiche technique, sommes de contrôle, journal.
  `src/fiche-appareil.json` est un relevé figé, sans donnée propre à un appareil.
- `resources/theme/coffeelink.ts` — thème, seul endroit où se règle une couleur ou une taille ; `npm run theme` le
  régénère dans `genere/`. Règles d'écran : `../DESIGN.md`.
- `src/jetons.rs`, `src/http/handlers/mcp.rs` — accès MCP ; les outils (`mcp/outils.rs`) appellent les
  handlers des routes HTTP, jamais le runtime pour agir. Une lecture ne met rien en file.
- `src/grains.rs`, `resources/js/grains/` — configurations mémorisées et visuels des grains ; les
  trames sont dans `coffeelink-core`. Illustrations de `public/grains/` : propriété de De'Longhi.
- `resources/js/machine.ts`, `resources/js/ChoixMachine.tsx` — machine affichée, commune à toutes les
  pages ; `resources/js/machines/` — configuration d'une machine.
- `tests/` — tests HTTP (`#[laravel::test]`), un seul exécutable : tout nouveau fichier se déclare dans `tests/tout.rs`.
- `essais/` — scénarios de navigateur : `machine.ts` simule la machine, `banc.ts` démarre le serveur face à elle
  (ports 8300+ et 3300+, base en mémoire, sans `app/.env`) ; un scénario s'ajoute à la table de `lancer.ts`.
  Attendre une condition (`verifier`), jamais une durée.

## Commandes

- Avant de rendre un travail : `scripts/verifier.sh` (à la racine), le script même de la CI ;
  `scripts/verifier.sh serveur` ou `interface` pour une moitié.
- Tests : `cargo test --workspace` ; lint : `cargo clippy --workspace --all-targets` ; format : `cargo fmt`
- Un seul groupe de tests HTTP : `cargo test -p coffeelink machines::`
- Interface (dans `app/`) : `npm run types:check`, `npm run check`, `npm run test`, `npm run build`
  — TypeScript 7 strict (`tsconfig.json`) et oxlint typé (bloc `lint` de `vite.config.ts`) : aucun avertissement
  toléré ; une exception se justifie sur sa ligne (`oxlint-disable-next-line règle -- raison`)
- Navigateur (dans `app/`, Chrome installé) : `npm run essais` compile puis joue tous les scénarios ;
  `node essais/lancer.ts grains --photos` n'en joue qu'un, sans recompiler, et garde ses captures dans
  `storage/essais/`. `npm run simulateur` laisse le serveur et sa machine simulée ouverts, à essayer à la main.
- Astryx (dans `app/`) : `npm run astryx -- <commande>`

## Conventions

- Ne jamais déduire une API de Laravel PHP : lire la documentation de la version installée avec la
  compétence `writing-laravel-rust-apps`.
- Handlers courts ; toute logique de protocole ou d'état va dans les crates.

## Compétences (`.agents/skills/`)

`writing-laravel-rust-apps`, `testing-laravel-rust-apps`, `inertia-frontend`, `upgrading-laravel-rust`.

<!-- ASTRYX:START -->
Astryx v0.7.36 · 180 components
CLI: run every command as `npx astryx <cmd>` (shown below as `astryx ...`).

SETUP (once, in app entry e.g. main.tsx) — without these, components render unstyled:
  import "@astryxdesign/core/reset.css";
  import "@astryxdesign/core/astryx.css";
  reset.css makes the page follow the OS light/dark setting. Existing app whose own colors don't follow it (no light-dark() or prefers-color-scheme): add :where(html:not([data-theme])) { color-scheme: light } after the imports, plus .dark { color-scheme: dark } if it puts .dark on <html>. A <Theme> doesn't change the app's own colors.

WORKFLOW — start every page from a template, never from scratch:
1. `astryx build "<idea>"` — names the template to scaffold from and the parts it lacks.
2. `astryx template <name> <path>` — scaffold it; keep its frame, gap and padding; replace the content.
3. `astryx component <Name>` to read props before using one; `astryx template <Block>` prints a block example to read for a part it lacks. Astryx names differ from other libraries: buttons, badges, tokens and tabs take their text in `label` (Text, Heading and Link take children), booleans start with `is` or `has` (`isOpen`, `isDisabled`), and every input takes `value` and `onChange`.
Changing an existing page? Keep it: skip step 2 and add components inside its sections; read a block example when it helps.
Before you deliver a build, run `astryx doctor --built <dir>`; don't deliver it if it fails.
When asked to share a page as one file, run `astryx experimental export <page.tsx>`: the file opens anywhere and its controls work; `--reverse` gets the source back.

RULES:
- No <div> — components handle all layout and spacing.
- Read `astryx docs layout` before changing a template's frame.
- Dense data = rows (Table, List/Item), not Card-wrapped lists. Badge = counts only.
- Style with component props first, then tokens (var(--color-*|--spacing-*|--radius-*)). No raw hex/px. No StyleX/Tailwind compiler here — don't use xstyle/utility classes directly. Some templates use StyleX and need a compiler plugin; see `astryx docs styling-overview`.
- Palettes and custom colors go through the theme, never :root overrides; so does a denser or roomier app, never gap and padding changes page by page. A change to one kind of part (the sidebar, its selected item, the gaps in a form) is a theme change too, not props on one page. Run `astryx theme add <slug>` to import; in code, extend an imported theme to customize it; `theme eject <slug>` only forks source. See `astryx docs theme`.
- SELF-CHECK: re-read the file; replace any raw <div>/<span>, imported .css/@apply, or hardcoded #hex/px with the component or a token.

`astryx help` lists every command. Key ones beyond the workflow:
  search "<query>"   find any component / hook / doc / template
  discover <words>   integrations you could add
  docs <topic>       getting-started, principles, tokens, theme … (`astryx docs` lists all)
  docs cli           commands and API reference
  docs authoring     build an integration package, and every field it holds
  upgrade --from <old version> --apply   run after a dependency bump
To remove this block, run `astryx init --remove-agents`, which removes it from the agent files at the project root and in the folder you run it in; from any other file it leaves, delete everything from ASTRYX:START to ASTRYX:END.
<!-- ASTRYX:END -->
