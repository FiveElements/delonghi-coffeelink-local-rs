import { useEffect, useState } from 'react';

import { appeler } from './etat';

/** Réponse de `GET /api/stats`. */
export interface Statistiques {
    stats: Record<string, number>;
    readAt: Record<string, number>;
    ranges: { known: [number, number][] };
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
