import { useEffect, useState } from 'react';

import { appeler, raison } from './etat';
import type { Releve } from './statistiques/donnees';

/** Réponse de `GET /api/stats`. */
export interface Statistiques {
    stats: Record<string, number>;
    readAt: Record<string, number>;
    ranges: { known: [number, number][] };
}

/** Les compteurs enregistrés d'une machine, relus chaque fois que `version` change. */
export function useStatistiques(machine: string, version: number) {
    const [statistiques, setStatistiques] = useState<Releve | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);
    useEffect(() => {
        const abandon = new AbortController();
        appeler<Releve>('stats', machine, { signal: abandon.signal }).then(
            (s) => {
                if (abandon.signal.aborted) return;
                setStatistiques(s);
                setErreur(null);
            },
            (e: unknown) => {
                if (!abandon.signal.aborted) setErreur(raison(e));
            },
        );
        return () => abandon.abort();
    }, [machine, version]);
    return { statistiques, erreur };
}
