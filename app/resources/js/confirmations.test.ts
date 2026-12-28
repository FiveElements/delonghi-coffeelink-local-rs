import { afterEach, expect, it, vi } from 'vite-plus/test';

import { confirmationRequise, exigerConfirmation } from './confirmations';

afterEach(() => vi.unstubAllGlobals());

it('ne retire que la question visée, et la remet', () => {
    const memoire = new Map<string, string>();
    vi.stubGlobal('window', new EventTarget());
    vi.stubGlobal('localStorage', {
        getItem: (c: string) => memoire.get(c) ?? null,
        setItem: (c: string, v: string) => memoire.set(c, v),
        removeItem: (c: string) => memoire.delete(c),
    });
    exigerConfirmation('dispense', false);
    expect([confirmationRequise('dispense'), confirmationRequise('power')]).toEqual([false, true]);
    // La clé de la version Node.js : un renoncement déjà fait reste valable.
    expect([...memoire]).toEqual([['delonghi.confirm.dispense', 'off']]);
    exigerConfirmation('dispense', true);
    expect(confirmationRequise('dispense')).toBe(true);
});

it('pose la question quand la mémoire locale est refusée', () => {
    vi.stubGlobal('window', new EventTarget());
    const refuser = () => {
        throw new Error('refusé');
    };
    vi.stubGlobal('localStorage', { getItem: refuser, setItem: refuser, removeItem: refuser });
    exigerConfirmation('power', false);
    expect(confirmationRequise('power')).toBe(true);
});
