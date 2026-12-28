import { useSyncExternalStore } from 'react';

/** Les seuls gestes dont la question peut être retirée. Une écriture dans la machine la garde toujours. */
export const GESTES = ['power', 'dispense'] as const;
export type Geste = (typeof GESTES)[number];

const EVENEMENT = 'confirmations';
const cle = (g: Geste) => `delonghi.confirm.${g}`;

/** Seul un renoncement explicite retire la question : sans mémoire locale, elle est posée. */
export function confirmationRequise(g: Geste): boolean {
    try {
        return localStorage.getItem(cle(g)) !== 'off';
    } catch {
        return true;
    }
}

export function exigerConfirmation(g: Geste, requise: boolean) {
    try {
        if (requise) localStorage.removeItem(cle(g));
        else localStorage.setItem(cle(g), 'off');
    } catch {
        // Le navigateur refuse la mémoire locale : la question reste posée.
    }
    window.dispatchEvent(new Event(EVENEMENT));
}

function abonner(prevenir: () => void) {
    // « storage » ne prévient que les autres onglets.
    window.addEventListener(EVENEMENT, prevenir);
    window.addEventListener('storage', prevenir);
    return () => {
        window.removeEventListener(EVENEMENT, prevenir);
        window.removeEventListener('storage', prevenir);
    };
}

export const useConfirmationRequise = (g: Geste) =>
    useSyncExternalStore(
        abonner,
        () => confirmationRequise(g),
        () => true,
    );
