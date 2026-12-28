import { expect, test } from 'vite-plus/test';

import { choisirNatures, libellePortees } from './jetons';

test('les portées se lisent par catégorie, avec leurs accents', () => {
    expect(libellePortees(['boissons:lecture', 'reglages:lecture', 'boissons:action'])).toBe(
        'Boissons (lecture, action), Réglages (lecture)',
    );
    expect(libellePortees([])).toBe('Aucune');
});

test('choisir les natures d’une catégorie laisse les autres intactes', () => {
    const portees = ['grains:lecture', 'boissons:lecture'];
    expect(choisirNatures(portees, 'boissons', ['action'])).toEqual(['grains:lecture', 'boissons:action']);
    expect(choisirNatures(portees, 'grains', [])).toEqual(['boissons:lecture']);
});
