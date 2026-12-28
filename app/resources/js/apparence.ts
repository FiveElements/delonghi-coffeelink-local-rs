import { useSyncExternalStore } from 'react';

/** `system` : comme l'appareil. */
export type Apparence = 'system' | 'light' | 'dark';

/** La clé de la version Node.js. Lue aussi par `resources/views/app.html`, avant le premier affichage. */
const CLE = 'delonghi.theme';
const EVENEMENT = 'apparence';

export function apparenceRetenue(): Apparence {
    try {
        const retenue = localStorage.getItem(CLE);
        return retenue === 'light' || retenue === 'dark' ? retenue : 'system';
    } catch {
        return 'system';
    }
}

export function choisirApparence(apparence: Apparence) {
    try {
        if (apparence === 'system') localStorage.removeItem(CLE);
        else localStorage.setItem(CLE, apparence);
    } catch {
        // Sans mémoire locale, l'appareil décide.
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

export const useApparence = () => useSyncExternalStore(abonner, apparenceRetenue, (): Apparence => 'system');
