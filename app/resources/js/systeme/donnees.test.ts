import { expect, test } from 'vite-plus/test';

import type { Ligne } from '../etat';
import { filtrer, hexa, libelleVersion, nomsSaisis } from './donnees';

const ligne = (id: number, sens: Ligne['sens'], sujet: string, resume: string): Ligne => ({
    id,
    at: id,
    sens,
    sujet,
    resume,
    repetitions: 1,
});

test('le journal se filtre par sens et par texte', () => {
    const lignes = [ligne(1, 'entrant', 'état', 'd0 12'), ligne(2, 'systeme', 'tâche', 'Écoute terminée')];
    const ids = (...a: [Parameters<typeof filtrer>[1], string]) => filtrer(lignes, ...a).map((l) => l.id);
    expect(ids('tous', '')).toEqual([1, 2]);
    expect(ids('entrant', '')).toEqual([1]);
    expect(ids('tous', ' écoute ')).toEqual([2]);
    expect(ids('entrant', 'écoute')).toEqual([]);
});

test('les noms saisis se séparent et ne se répètent pas', () => {
    expect(nomsSaisis(' d001_a, d002_b\nd001_a ')).toEqual(['d001_a', 'd002_b']);
    expect(nomsSaisis('  ')).toEqual([]);
});

test('le commit ne se montre que s’il est connu', () => {
    expect(libelleVersion({ version: '1.2.3', commit: '0123456' })).toBe('Version 1.2.3 (commit 0123456)');
    expect(libelleVersion({ version: '1.2.3', commit: null })).toBe('Version 1.2.3');
});

test('une somme garde ses quatre chiffres', () => {
    expect(hexa(0x2a)).toBe('0x002a');
});
