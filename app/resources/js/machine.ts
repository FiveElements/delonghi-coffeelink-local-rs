import { useCallback, useState } from 'react';

import type { VueMachine } from './etat';

/** La même clé que la version Node.js : un navigateur garde son choix d'une version à l'autre. */
const CLE = 'delonghi.machine';

/** La machine que ce navigateur regardait. C'est une préférence d'affichage, inconnue du serveur. */
export function machineRetenue(): string | null {
    try {
        return localStorage.getItem(CLE);
    } catch {
        return null; // Stockage refusé : le serveur propose alors la sienne.
    }
}

export function retenirMachine(id: string | null) {
    try {
        if (id === null) localStorage.removeItem(CLE);
        else localStorage.setItem(CLE, id);
    } catch {
        // Sans mémoire, la prochaine page repartira de la machine par défaut.
    }
}

/** La machine à montrer en arrivant : celle retenue si elle existe encore, sinon celle par défaut. */
export function machineDepart(machines: { id: string }[], retenue: string | null): string | undefined {
    return (machines.find((m) => m.id === retenue) ?? machines[0])?.id;
}

/**
 * La machine que montre cette page.
 *
 * Fixée à l'arrivée : ni un autre onglet, ni une nouvelle machine par défaut ne la changent sous les
 * yeux de quelqu'un qui s'apprête à agir. Si elle est retirée, `machine` devient `undefined` et rien
 * ne la remplace d'office : c'est à l'utilisateur d'en choisir une autre, avec `ChoixMachine`.
 */
export function useMachineChoisie(machines: VueMachine[]) {
    const [choisie, setChoisie] = useState(() => machineDepart(machines, machineRetenue()));
    const choisir = useCallback((id: string) => {
        retenirMachine(id);
        setChoisie(id);
    }, []);
    return { machine: machines.find((m) => m.id === choisie), choisir };
}
