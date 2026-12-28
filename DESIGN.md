# Design

Une télécommande de cuisine : on la tient debout devant la machine. L'état et l'arrêt se lisent d'un coup d'œil, tout le reste
s'efface. L'idée directrice est la **tôle émaillée** : vert émail, fonds céladon qui font ressortir le brun des cafés, un seul rouge.

## Où ça se règle

- `app/resources/theme/coffeelink.ts` : couleurs, polices, tailles, rayons, mouvement. **Nulle part ailleurs.** Puis
  `npm run theme` (dans `app/`), qui régénère `genere/` — à commiter, jamais à modifier à la main.
- `app/resources/css/app.css` : chargement des polices (livrées avec l'application) et fondu entre pages.
- `app/resources/js/Cadre.tsx` : navigation, marges, largeur maximale. Une page ne fournit que son contenu.

## Couleurs

| Rôle | Jeton | Emploi |
|---|---|---|
| Émail | `--color-accent` | ce qui lance, ce qui est choisi, « prête » |
| Cerise plein | `variant="arret"` d'un bouton | **arrêter la machine**, rien d'autre |
| Cerise pâle | `variant="destructive"` | supprimer, oublier, confirmer un arrêt |
| Céladon | `--color-background-muted` | derrière un dessin de boisson ou de café |
| Ambre | `warning` | la machine demande quelque chose |

Chaque couleur est une paire clair/sombre. Le menu permet d'imposer l'un ou l'autre, ou de suivre l'appareil (`apparence.ts`). Contraste minimal : 4,5:1 pour le texte, 3:1 pour un bord de champ.
Une couleur ne porte jamais seule un sens : un mot l'accompagne.

## Typographie

Barlow pour le texte, Barlow Semi Condensed pour les titres et les noms de boissons, qui doivent tenir dans une demi-largeur de
téléphone. `Heading` 1 pour la page, 2 pour une section, 3 pour un objet. `display-3` est réservé à l'état de la machine,
`display-2` au pourcentage d'une préparation. Au doigt, le thème agrandit seul le texte et les cibles (44 px).

## Règles d'écran

- **Un seul bouton plein (`primary`) par objet** : l'action pour laquelle on est venu. Réglages en `ghost`, le reste en `secondary`.
- Un bouton garde son texte. Icônes `lucide-react`, toujours dans `<Icon>`, pour les actions qui reviennent d'une page à l'autre :
  `RefreshCw` lire, `SlidersHorizontal` régler, `Trash2` supprimer, `Plus` créer, `Power` allumer, `Square` arrêter.
- `Card` pour un objet qu'on manipule (une boisson, un café, l'état). Une liste de valeurs est une `Table` ou une `MetadataList`.
- Sous 1024 px, la navigation passe en barre basse et en tiroir. Rien ne défile de côté à 320 px : sur un téléphone, une table
  large regroupe ses colonnes (voir le journal de `Pilotage.tsx`).
- Titre de section et son action sur une ligne : `HStack justify="between" wrap="wrap"`.

## États

- **Chargement** : `Skeleton` à la taille du contenu attendu. **Lecture sur la machine** : `ProgressBar` avec son compte.
- **Vide** : `EmptyState` avec une icône, qui dit quoi faire.
- **Erreur** : `Banner` avec la phrase du serveur. **Action impossible** : bouton désactivé, raison en `tooltip`.
- **Mouvement** : il montre un changement d'état, jamais une décoration, et s'efface avec `prefers-reduced-motion`.

Avant de livrer une page : la regarder à 390, 820 et 1280 px, en clair et en sombre.
