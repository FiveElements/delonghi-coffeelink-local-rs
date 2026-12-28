import { describe, expect, it } from 'vite-plus/test';

import { machineDepart } from '../machine';
import { compter, direCle, direRetrait, direSonde } from './donnees';

describe('machine montrée', () => {
    const machines = [{ id: 'm2' }, { id: 'm1' }];

    it('est celle retenue, sinon celle par défaut', () => {
        expect(machineDepart(machines, 'm1')).toBe('m1');
        expect(machineDepart(machines, null)).toBe('m2');
        expect(machineDepart(machines, 'm9')).toBe('m2');
        expect(machineDepart([], 'm1')).toBeUndefined();
    });
});

describe('comptes rendus', () => {
    const sonde = { reachable: true, isMachine: true, status: 200, error: null };

    it("distinguent la machine, un autre appareil et l'absence de réponse", () => {
        expect(direSonde('Adresse enregistrée', sonde, 'AC000W0TEST', ['a', 'b'])).toEqual({
            status: 'success',
            title: 'Adresse enregistrée, et la machine répond',
            description: 'Numéro de série : AC000W0TEST. Lecture du modèle et des noms lancée (2 propriétés).',
        });
        expect(direSonde('X', { ...sonde, isMachine: false, status: 404 }, null).description).toContain('HTTP 404');
        const muette = { reachable: false, isMachine: false, status: null, error: 'délai dépassé' };
        expect(direSonde('X', muette, null)).toMatchObject({ status: 'warning', title: "X, mais personne n'y répond" });
    });

    it("n'annoncent une session mémorisée que si elle l'est", () => {
        const cle = { keyId: 42, changed: true, initialRead: null, cloudSession: false };
        expect(direCle(cle, true).description).toContain("n'a pas pu");
        expect(direCle(cle, false).description).toBeUndefined();
    });

    it("disent ce que l'environnement remet en place", () => {
        expect(direRetrait('Cuisine', { removed: true }).title).toContain('supprimée');
        const vide = { reset: true, cleared: { props: 1, stats: 0 }, envRestored: ['ip', 'lanKey'] } as const;
        const rapport = direRetrait('Cuisine', { ...vide, envRestored: [...vide.envRestored] });
        expect(rapport.description).toContain('MACHINE_IP, LANIP_KEY');
    });

    it('accordent les nombres', () => {
        expect(compter({ props: 1, stats: 2, beanSystems: 0, recipes: 1 })).toBe(
            '1 propriété, 2 compteurs, 0 profil de grains, 1 recette',
        );
    });
});
