import { expect, test } from 'vite-plus/test';

import type { File, Tache } from '../etat';
import { adressePhoto, brouillonDe, differe, sansPhoto, suivreFile, zone, type Fiche, type Grain } from './donnees';

const fiche: Fiche = { id: 'b1', name: 'A', grinder: 4, temperature: 3, aroma: 2, roast: null, at: 1, imageAt: 7 };

test('le cadrage garde le rapport et reste dans la photo', () => {
    for (const [l, h] of [
        [4000, 3000],
        [3000, 4000],
        [300, 340],
        [10, 2000],
    ] as const) {
        for (const zoom of [1, 2.5, 4]) {
            for (const x of [0, 0.5, 1]) {
                const z = zone(l, h, { zoom, x, y: 1 - x });
                expect(z.largeur / z.hauteur).toBeCloseTo(300 / 340);
                expect(Math.min(z.x, z.y)).toBeGreaterThanOrEqual(0);
                expect(z.x + z.largeur).toBeLessThanOrEqual(l + 1e-6);
                expect(z.y + z.hauteur).toBeLessThanOrEqual(h + 1e-6);
            }
        }
    }
});

test('un brouillon intact ne diffère pas, une photo retirée si', () => {
    const b = brouillonDe(fiche);
    expect(differe(b, fiche)).toBe(false);
    expect(differe({ ...b, aroma: 3 }, fiche)).toBe(true);
    expect(differe({ ...b, image: null }, fiche)).toBe(true);
});

test('une photo enregistrée ne reste à envoyer que si elle a changé entre-temps', () => {
    const b = { ...brouillonDe(fiche), aroma: 3, image: 'a' };
    expect(sansPhoto(b, 'a')).toEqual({ ...b, image: undefined });
    expect(sansPhoto(b, 'b')).toBe(b);
});

test("l'adresse d'une photo désigne la machine et la version", () => {
    expect(adressePhoto('m2', fiche)).toBe('/api/beanpresets/image?id=b1&v=7&machine=m2');
    const { id: _, ...reste } = fiche;
    const grain: Grain = { ...reste, index: 3, visible: true, isToggle: false };
    expect(adressePhoto('m1', grain)).toBe('/api/beans/visual/image?index=3&v=7&machine=m1');
    expect(adressePhoto('m1', { ...grain, imageAt: null })).toBeNull();
});

test("un échec ne se montre plus dès qu'une autre demande est partie", () => {
    const tache = (label: string, etat: Tache['etat']) => ({ label, etat }) as Tache;
    const file = (encours: Tache | null, ...finies: Tache[]): File => ({ encours, attente: [], finies, total: 0 });
    const rate = tache('Écriture du profil 2', 'echouee');
    expect(suivreFile(file(null, tache('Lecture des compteurs', 'faite'), rate)).echec).toBe(rate);
    expect(suivreFile(file(null, tache('Balayage des grains 0–5', 'faite'), rate)).echec).toBeNull();
    expect(suivreFile(file(null, tache("Ordre d'affichage du profil 2", 'faite'), rate)).echec).toBe(rate);
    const enCours = tache('Vérification du profil 2', 'encours');
    expect(suivreFile(file(enCours, rate))).toEqual({ enCours, echec: null });
});
