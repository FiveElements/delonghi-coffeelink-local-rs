/** Réponse de `GET /api/mcp-tokens`. */
export interface Jetons {
    tokens: Jeton[];
    categories: string[];
    naturesParCategorie: Record<string, string[]>;
}

export interface Jeton extends Record<string, unknown> {
    id: number;
    name: string;
    /** `catégorie:nature` */
    scopes: string[];
    createdAt: number;
    lastUsedAt: number | null;
    revokedAt: number | null;
}

/** Réponse à une création : la seule qui porte le jeton. */
export interface JetonCree {
    name: string;
    token: string;
}

/** Un identifiant du protocole n'a pas d'accent. */
const CATEGORIES: Record<string, string> = {
    statut: 'Statut',
    journal: 'Journal',
    boissons: 'Boissons',
    profils: 'Profils',
    grains: 'Grains',
    recettes: 'Recettes',
    reglages: 'Réglages',
};

export const libelleCategorie = (categorie: string) => CATEGORIES[categorie] ?? categorie;

/** « Boissons (lecture, action), Grains (lecture) » */
export function libellePortees(portees: string[]): string {
    const natures = new Map<string, string[]>();
    for (const portee of portees) {
        // Une portée inattendue s'affiche : un droit ne se cache pas.
        const [categorie = portee, nature = '?'] = portee.split(':');
        natures.set(categorie, [...(natures.get(categorie) ?? []), nature]);
    }
    return [...natures].map(([c, n]) => `${libelleCategorie(c)} (${n.join(', ')})`).join(', ') || 'Aucune';
}

/** Remplace, dans `portees`, celles d'une catégorie. */
export function choisirNatures(portees: string[], categorie: string, natures: string[]): string[] {
    const autres = portees.filter((p) => !p.startsWith(`${categorie}:`));
    return [...autres, ...natures.map((n) => `${categorie}:${n}`)];
}

/** La commande qui branche Claude Code sur ce serveur. */
export const commandeClaude = (origine: string, jeton: string) =>
    `claude mcp add --transport http delonghi ${origine}/mcp --header "Authorization: Bearer ${jeton}"`;
