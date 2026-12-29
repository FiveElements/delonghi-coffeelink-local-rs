import { useState } from 'react';

import { appeler, raison } from './etat';

/** Ce qui sera fait si l'utilisateur confirme. */
export interface Demande {
    titre: string;
    description: string;
    action: string;
    confirmer: () => Promise<unknown>;
}

/** Les demandes d'une page à une machine : une confirmation à la fois, et la raison du dernier refus. */
export function useActions(machine: string) {
    const [demande, demander] = useState<Demande | null>(null);
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);

    async function agir(action: () => Promise<unknown>) {
        setEnvoi(true);
        setEchec(null);
        try {
            await action();
        } catch (e) {
            setEchec(raison(e));
        } finally {
            setEnvoi(false);
            demander(null);
        }
    }
    const poster = <T = unknown>(chemin: string, corps: object = {}) =>
        appeler<T>(chemin, machine, { method: 'POST', corps });
    const oublierRefus = () => setEchec(null);
    return { demande, demander, envoi, echec, oublierRefus, agir, poster };
}

export type Actions = ReturnType<typeof useActions>;
