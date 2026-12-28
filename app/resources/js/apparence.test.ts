import { afterEach, expect, it, vi } from 'vite-plus/test';

import { apparenceRetenue, choisirApparence } from './apparence';

afterEach(() => vi.unstubAllGlobals());

it("garde un choix, et n'écrit rien pour suivre l'appareil", () => {
    const memoire = new Map<string, string>();
    vi.stubGlobal('window', new EventTarget());
    vi.stubGlobal('localStorage', {
        getItem: (c: string) => memoire.get(c) ?? null,
        setItem: (c: string, v: string) => memoire.set(c, v),
        removeItem: (c: string) => memoire.delete(c),
    });
    expect(apparenceRetenue()).toBe('system');
    choisirApparence('dark');
    expect([...memoire]).toEqual([['delonghi.theme', 'dark']]);
    expect(apparenceRetenue()).toBe('dark');
    choisirApparence('system');
    expect(memoire.size).toBe(0);
    memoire.set('delonghi.theme', 'inconnu');
    expect(apparenceRetenue()).toBe('system');
});
