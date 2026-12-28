import type { Profils, Recette, Recettes } from './boissons';

/** Ce que la machine sait garder d'un nom, en unités UTF-16. */
export const NOM_MAX = 10;
/** Ce que la machine sait garder d'un ordre. */
export const ORDRE_MAX = 12;

interface Favorite {
    id: number;
    label: string | null;
    machineName: string | null;
}

export interface Profil {
    id: number;
    name: string | null;
    icon: number | null;
    order: Favorite[] | null;
}

export interface Emplacement {
    slot: number;
    beverageId: number;
    name: string | null;
    icon: number | null;
}

/** Réponse complète de `GET /api/profiles`. */
export interface TousProfils extends Omit<Profils, 'profiles'> {
    model: { key: string; nProfiles: number; nCustomRecipes: number; namesCustomizable: boolean };
    profiles: (Profil & Profils['profiles'][number])[];
    customs: Emplacement[];
}

/** Ce que donnerait le transfert d'une recette, calculé par le serveur. */
interface Transfert {
    /** Pourquoi aucun emplacement ne convient. */
    message: string | null;
    emplacements: { slot: number; retiresLabels: string[] }[];
}

export type RecettesTransferables = Omit<Recettes, 'recipes'> & { recipes: (Recette & { transfert: Transfert })[] };

export const nomProfil = (p: Pick<Profil, 'id' | 'name'>) => p.name || `Profil ${p.id}`;
export const nomEmplacement = (e: Pick<Emplacement, 'slot' | 'name'>) => e.name || `Emplacement ${e.slot}`;
export const nomFavorite = (f: Favorite) => f.machineName ?? f.label ?? `Boisson ${f.id}`;

/** L'ordre lu, sans les places vides que la machine remplit de zéros. */
export const favorites = (p: Profil) => (p.order ?? []).filter((f) => f.id !== 0);

/** Pourquoi l'ordre ne peut pas être réécrit, ou rien. */
export function refusOrdre(p: Profil): string | null {
    const ids = favorites(p).map((f) => f.id);
    if (!ids.length) return "L'ordre n'a pas été lu.";
    // Une liste trop longue serait tronquée : des boissons disparaîtraient de l'écran de la machine.
    if (ids.length > ORDRE_MAX) return `La machine donne ${ids.length} boissons, et n'en accepte que ${ORDRE_MAX}.`;
    if (new Set(ids).size < ids.length) return "L'ordre lu contient deux fois la même boisson.";
    return null;
}

export function refusNom(nom: string): string | null {
    if (!nom.trim()) return 'Le nom est vide.';
    return nom.trim().length > NOM_MAX ? `${NOM_MAX} caractères au plus.` : null;
}

/** Échange un élément et son voisin ; rend la même liste au bord. */
export function deplacer<T>(liste: T[], i: number, pas: -1 | 1): T[] {
    const j = i + pas;
    if (j < 0 || j >= liste.length) return liste;
    const suite = [...liste];
    [suite[i], suite[j]] = [suite[j], suite[i]];
    return suite;
}
