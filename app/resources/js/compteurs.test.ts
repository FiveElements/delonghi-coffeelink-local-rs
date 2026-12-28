import { expect, test } from 'vite-plus/test';

import { compteursConnus } from './compteurs';

test('seuls les compteurs connus et reçus sont montrés, un zéro compris', () => {
    const statistiques = {
        stats: { '101': 5, '105': 0, '106': 2_469_000, '3000': 9105 },
        readAt: { '101': 1, '105': 2, '106': 3, '3000': 4 },
        ranges: { known: [] },
    };
    // L'espace des milliers est insécable, et change selon la version d'ICU.
    const vus = compteursConnus(statistiques).map((c) => [c.id, c.valeur.replace(/\s/g, ' '), c.luA]);
    expect(vus).toEqual([
        [3000, '9 105', 4],
        [106, '1 235 L', 3],
        [105, '0', 2],
    ]);
});
