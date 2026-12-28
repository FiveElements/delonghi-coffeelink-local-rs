import { describe, expect, it } from 'vite-plus/test';

import { deplacer, favorites, refusNom, refusOrdre, type Profil } from './profils';

const profil = (...ids: number[]): Profil => ({
    id: 1,
    name: null,
    icon: null,
    order: ids.map((id) => ({ id, label: null, machineName: null })),
});

describe('ordre des boissons', () => {
    it('ignore les places vides', () => {
        expect(favorites(profil(7, 0, 1, 0)).map((f) => f.id)).toEqual([7, 1]);
        expect(refusOrdre(profil(7, 0, 1, 0))).toBeNull();
    });

    it("refuse de réécrire ce qui n'est pas lu, déborde ou se répète", () => {
        expect(refusOrdre({ ...profil(), order: null })).toContain('pas été lu');
        expect(refusOrdre(profil(0, 0))).toContain('pas été lu');
        expect(refusOrdre(profil(...Array.from({ length: 12 }, (_, i) => i + 1)))).toBeNull();
        expect(refusOrdre(profil(...Array.from({ length: 13 }, (_, i) => i + 1)))).toContain('13');
        expect(refusOrdre(profil(1, 1))).toContain('deux fois');
    });

    it('échange deux voisins et ne sort pas de la liste', () => {
        const liste = [1, 2, 3];
        expect(deplacer(liste, 1, -1)).toEqual([2, 1, 3]);
        expect(deplacer(liste, 1, 1)).toEqual([1, 3, 2]);
        expect(deplacer(liste, 0, -1)).toEqual(liste);
        expect(deplacer(liste, 2, 1)).toEqual(liste);
        expect(liste).toEqual([1, 2, 3]);
    });
});

it('juge un nom comme le serveur', () => {
    expect(refusNom('  ')).toContain('vide');
    expect(refusNom('dix-lettre')).toBeNull();
    expect(refusNom('onze-lettre')).toContain('10');
    // Un émoji compte pour deux dans la mémoire de la machine.
    expect(refusNom('☕🥛🥛🥛🥛🥛')).toContain('10');
});
