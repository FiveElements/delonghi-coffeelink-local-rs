import { expect, test } from 'vite-plus/test';

import { inconnus, repartir, tsv, type Connu } from './donnees';

test('les catégories additionnent leurs deux compteurs, et le total dit ce qui manque', () => {
    const vu = repartir({ '3000': 100, '3001': 10, '3003': 5, '3021': 0, '3025': 7 });
    expect(vu.categories.map((c) => [c.cle, c.valeur])).toEqual([
        ['beverageBlack', 100],
        ['beverageHotMilk', 15],
        ['tea', 7],
        ['choco', 0],
    ]);
    expect([vu.total, vu.partiel]).toEqual([122, false]);
    expect(repartir({ '3003': 5 })).toEqual({ categories: [], total: 0, partiel: true });
});

test('les compteurs sans sens connu restent des numéros, dans leur ordre', () => {
    const known = [{ id: 105 }] as Connu[];
    expect(inconnus({ stats: { '3047': 2, '105': 1, '101': 9 }, known })).toEqual([
        { id: 101, valeur: 9 },
        { id: 3047, valeur: 2 },
    ]);
});

test('un tableau se copie en colonnes', () => {
    expect(
        tsv([
            ['Id', 'Valeur'],
            [105, 9105],
        ]),
    ).toBe('Id\tValeur\r\n105\t9105');
});
