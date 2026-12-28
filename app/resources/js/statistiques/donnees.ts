import type { Statistiques } from '../compteurs';

/** Un compteur numéroté dont le sens est établi. */
export type Connu = {
    id: number;
    key: string;
    raw: number;
    value: number;
    unit: string | null;
    at: number;
};

/** Un compteur que la machine publie sous un nom. */
export type Nomme = {
    prop: string;
    key: string | null;
    label: string | null;
    source: 'apk' | 'eletta';
    famille: 'usage' | 'entretien';
    /** La machine a répondu qu'elle ne l'a pas : ce n'est ni zéro, ni « jamais lu ». */
    absent: boolean;
    illisible: boolean;
    raw: number | null;
    value: number | null;
    unit: string | null;
    breakdown: Record<string, unknown> | null;
    at: number;
};

export type Mot = {
    id: number;
    value: number;
    key: string | null;
    unit: string | null;
};

/** Réponse complète de `GET /api/stats`. */
export interface Releve extends Statistiques {
    count: number;
    scan: { remaining: number; total: number } | null;
    ranges: { known: [number, number][]; all: [number, number][] };
    named: Nomme[];
    namedScopes: { app: number; tous: number };
    sync: { at: number; words: Mot[] } | null;
    known: Connu[];
}

const LIBELLES: Record<string, string> = {
    beverageBlack: 'Boissons sans lait',
    beverageHotMilk: 'Boissons avec lait chaud',
    beverageHotMilkExtra: 'Boissons avec lait chaud (second compteur)',
    beverageColdMilk: 'Boissons avec lait froid',
    tea: 'Thés',
    choco: 'Chocolats',
    descales: 'Détartrages',
    filters: 'Filtres à eau',
    milkCleans: 'Nettoyages du circuit lait',
    waterLitres: 'Eau consommée',
    flowMs: 'Écoulement du dernier espresso',
    beanIndex: 'Profil de grains sélectionné',
    espressosSinceWrite: 'Espressos depuis la dernière écriture de profil',
    bevOther: 'Autres boissons',
    bevWater: "Boissons à l'eau",
    bevCounters: 'Compteurs de boissons (ventilés)',
    mugHot: 'Mugs chauds',
    mugCold: 'Mugs froids',
    espressi: 'Espressos',
    icedBev: 'Boissons glacées',
    mugBev: 'Boissons en mug',
    mugIcedBev: 'Boissons glacées en mug',
    coldBrewBev: 'Cold brew',
    waterSinceDescale: 'Eau depuis le dernier détartrage',
    waterSinceFilter: 'Eau depuis la pose du filtre',
    grounds: 'Marc dans le bac',
    waterHardness: "Dureté de l'eau",
    descaleStatus: 'État du détartrage',
    percentToDescale: 'Avant le prochain détartrage',
};

/** Une clé que cette interface ne connaît pas encore s'affiche telle quelle. */
export const libelle = (cle: string) => LIBELLES[cle] ?? cle;

export const nomDuCompteur = (c: Nomme) => c.label ?? (c.key ? libelle(c.key) : c.prop);

export const nombre = (v: number) => v.toLocaleString('fr-FR');

export const avecUnite = (v: number, unite: string | null) => (unite ? `${nombre(v)} ${unite}` : nombre(v));

export interface Categorie {
    cle: string;
    nom: string;
    valeur: number;
}

/**
 * Les boissons par catégorie, comme l'application les compte, et leur total.
 *
 * Le total est notre addition. `partiel` : une catégorie courante n'a pas encore été lue.
 */
export function repartir(stats: Record<string, number>): { categories: Categorie[]; total: number; partiel: boolean } {
    // Certains modèles répartissent une même catégorie sur deux compteurs.
    const somme = (id: number, second?: number) => {
        const premier = stats[id];
        if (premier === undefined) return null;
        return premier + (second === undefined ? 0 : Math.max(0, stats[second] ?? 0));
    };
    const lues = [
        { cle: 'beverageBlack', valeur: somme(3000, 3077) },
        { cle: 'beverageHotMilk', valeur: somme(3001, 3003) },
        { cle: 'beverageColdMilk', valeur: somme(3017) },
        { cle: 'tea', valeur: somme(3025) },
        { cle: 'choco', valeur: somme(3021) },
    ];
    const categories = lues.flatMap(({ cle, valeur }) => (valeur === null ? [] : [{ cle, nom: libelle(cle), valeur }]));
    return {
        categories,
        total: categories.reduce((t, c) => t + c.valeur, 0),
        // Le lait froid n'existe que sur quelques modèles : son absence ne rend pas le total partiel.
        partiel: lues.some((c) => c.valeur === null && c.cle !== 'beverageColdMilk'),
    };
}

/** Les compteurs sans sens connu, donnés bruts plutôt que mal nommés. */
export function inconnus({ stats, known }: Pick<Releve, 'stats' | 'known'>): { id: number; valeur: number }[] {
    const connus = new Set(known.map((k) => k.id));
    return Object.entries(stats)
        .map(([id, valeur]) => ({ id: Number(id), valeur }))
        .filter(({ id }) => !connus.has(id))
        .toSorted((a, b) => a.id - b.id);
}

/**
 * Des colonnes séparées par des tabulations, à coller dans un tableur.
 *
 * Les nombres partent sans séparateur de milliers : ce serait une espace que rien ne relit.
 */
export const tsv = (lignes: (string | number)[][]) => lignes.map((l) => l.join('\t')).join('\r\n');
