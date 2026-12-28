import { useEffect, useState } from 'react';

import { appeler } from './etat';

/** Réponse de `GET /api/stats`. */
export interface Statistiques {
    stats: Record<string, number>;
    readAt: Record<string, number>;
    ranges: { known: [number, number][] };
}

export interface Compteur extends Record<string, unknown> {
    id: number;
    libelle: string;
    valeur: string;
    luA: number;
}

const nombre = (v: number) => v.toLocaleString('fr-FR');

const CONNUS: { id: number; libelle: string; lire?: (v: number) => string }[] = [
    { id: 3000, libelle: 'Boissons sans lait' },
    { id: 3001, libelle: 'Boissons avec lait chaud' },
    { id: 3003, libelle: 'Boissons avec lait chaud (second compteur)' },
    { id: 3017, libelle: 'Boissons avec lait froid' },
    { id: 3021, libelle: 'Chocolats' },
    { id: 3025, libelle: 'Thés' },
    // La machine compte par demi-millilitre.
    { id: 106, libelle: 'Eau consommée', lire: (v) => `${nombre(Math.round(v / 2000))} L` },
    { id: 105, libelle: 'Détartrages' },
    { id: 108, libelle: 'Filtres à eau' },
    { id: 115, libelle: 'Nettoyages du circuit lait' },
];

/** Les compteurs dont le sens est connu, parmi ceux que la machine a donnés. */
export function compteursConnus({ stats, readAt }: Statistiques): Compteur[] {
    return CONNUS.filter(({ id }) => id in stats).map(({ id, libelle, lire = nombre }) => ({
        id,
        libelle,
        valeur: lire(stats[id]),
        luA: readAt[id],
    }));
}

/** Les compteurs enregistrés d'une machine, relus chaque fois que `version` change. */
export function useStatistiques<T extends Statistiques = Statistiques>(machine: string, version: number) {
    const [statistiques, setStatistiques] = useState<T | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);
    useEffect(() => {
        const abandon = new AbortController();
        appeler<T>('stats', machine, { signal: abandon.signal }).then(
            (s) => {
                if (abandon.signal.aborted) return;
                setStatistiques(s);
                setErreur(null);
            },
            (e: Error) => {
                if (!abandon.signal.aborted) setErreur(e.message);
            },
        );
        return () => abandon.abort();
    }, [machine, version]);
    return { statistiques, erreur };
}
