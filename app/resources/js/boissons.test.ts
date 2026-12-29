import { describe, expect, it } from 'vite-plus/test';

import {
    bornes,
    dessin,
    direMotif,
    jamaisPartie,
    profilsProposes,
    rayons,
    reglagesDirects,
    resumer,
    suivre,
    valeurAbsente,
    valeurDepart,
    type Boisson,
    type Catalogue,
} from './boissons';
import type { Monitor, Tache, VueMachine } from './etat';

const parametre = { unit: 'ml', kind: 'user' as const };

function boisson(plus: Partial<Boisson> = {}): Boisson {
    return {
        id: 1,
        label: 'Expresso',
        slug: 'espresso',
        category: 'cafe',
        ingredients: [1, 2],
        unaddressable: false,
        composable: false,
        icon: null,
        bounds: {
            at: 0,
            exact: true,
            params: [
                { ...parametre, id: 1, label: 'Café', min: 20, def: 40, max: 80 },
                { ...parametre, id: 2, label: 'Arôme', unit: '', min: 1, def: 3, max: 5 },
            ],
        },
        values: null,
        beanSystem: null,
        ...plus,
    };
}

const valeurs = (cafe: number, arome: number) => ({
    at: 0,
    exact: true,
    params: [
        { ...parametre, id: 1, label: 'Café', value: cafe },
        { ...parametre, id: 2, label: 'Arôme', unit: '', value: arome },
    ],
});

describe('réglages', () => {
    it("part de l'usine quand le profil n'est pas lu", () => {
        const { reglages, source } = reglagesDirects(boisson());
        expect(reglages).toEqual([
            { id: 1, value: 40 },
            { id: 2, value: 3 },
        ]);
        expect(source).toContain('usine');
    });

    it('écarte les valeurs de profil hors des bornes', () => {
        expect(reglagesDirects(boisson({ values: valeurs(60, 255) })).reglages).toEqual([
            { id: 1, value: 60 },
            { id: 2, value: 3 },
        ]);
    });

    it("omet un réglage que ni le profil ni l'usine ne donnent", () => {
        const b = boisson();
        b.bounds!.params[1]!.def = 0;
        expect(reglagesDirects(b).reglages).toEqual([{ id: 1, value: 40 }]);
        expect(valeurDepart(b, bornes(b)[1]!)).toBe(1);
    });

    it('ne règle rien sur des bornes douteuses', () => {
        const b = boisson();
        b.bounds!.exact = false;
        expect(bornes(b)).toEqual([]);
        expect(reglagesDirects(b).reglages).toEqual([]);
    });

    it("n'écrit 255 que dans une recette de la machine", () => {
        expect(valeurAbsente(boisson(), 1)).toBe(0);
        expect(valeurAbsente(boisson(), 2)).toBeUndefined();
        expect(valeurAbsente(boisson({ slug: 'cstm_recipe_1' }), 2)).toBe(255);
    });

    it('se résument en clair', () => {
        const reglages = [
            { id: 1, value: 40 },
            { id: 2, value: 3 },
            { id: 27, value: 1 },
        ];
        expect(resumer(boisson(), reglages)).toBe('Café 40 ml · Arôme 3 · 1 réglage technique');
        expect(resumer(boisson(), [{ id: 1, value: 0 }])).toBe('sans café');
    });
});

describe('catalogue', () => {
    const catalogue = (order: number[] | null): Catalogue => ({
        model: { type: '', nProfiles: 4, fallback: false },
        categories: { lait: 'Lait', cafe: 'Café' },
        beverages: [boisson(), boisson({ id: 7, category: 'lait' })],
        order,
    });

    it("suit l'ordre de la machine et ne perd aucune boisson", () => {
        expect(rayons(catalogue([7, 99])).map((r) => r.boissons.map((b) => b.id))).toEqual([[7], [1]]);
        expect(rayons(catalogue(null)).map((r) => r.titre)).toEqual(['Lait', 'Café']);
    });

    it('propose les profils nommés, ou tous si aucun ne l’est', () => {
        const p = (id: number, renamed: boolean) => ({ id, name: renamed ? 'Alix' : null, renamed });
        expect(profilsProposes({ profiles: [p(1, false), p(2, true)], active: null })).toEqual([
            { id: 2, nom: 'Alix' },
        ]);
        expect(profilsProposes({ profiles: [p(1, false)], active: null })).toEqual([{ id: 1, nom: 'Profil 1' }]);
    });

    it("n'invente pas de dessin", () => {
        expect(dessin(1, null)).toMatch(/^\/boissons\/.+\.webp$/);
        expect(dessin(9999, null)).toBeNull();
        expect(dessin(1, 9999)).toBeNull();
    });
});

describe('suivi', () => {
    const T = 1_000_000;
    const tache = (plus: Partial<Tache>): Tache => ({
        id: 't1',
        label: 'Expresso',
        rang: 1,
        partie: false,
        etat: 'attente',
        motif: null,
        faits: 0,
        total: 1,
        creeA: T,
        demarreA: null,
        finiA: null,
        ...plus,
    });
    const vue = (file: Partial<VueMachine['file']>, monitor: Partial<Monitor> | null = null) =>
        ({
            monitor: monitor && { at: T, auRepos: false, pourcent: 30, ...monitor },
            file: { encours: null, attente: [], finies: [], total: 0, ...file },
        }) as VueMachine;

    it('suit une préparation demandée puis sa progression', () => {
        expect(suivre(vue({ attente: [tache({ preparation: 7 })] }), T, null)).toMatchObject({
            enCours: true,
            boisson: 7,
        });
        const finies = [tache({ preparation: 7, etat: 'faite', finiA: T })];
        expect(suivre(vue({ finies }, {}), T + 1000, null)).toMatchObject({ enCours: true, boisson: 7 });
    });

    it('montre une préparation lancée ailleurs sans inventer sa boisson, et oublie un moniteur ancien', () => {
        expect(suivre(vue({}, {}), T, null)).toMatchObject({ enCours: true, boisson: null });
        expect(suivre(vue({}, {}), T + 60_000, null).enCours).toBe(false);
    });

    it('sait quand la boisson a fini, sans croire finie celle qui n’a pas commencé', () => {
        const encours = tache({ id: 't7', preparation: 7, etat: 'encours', demarreA: T });
        expect(suivre(vue({ encours }, { auRepos: true }), T, null).enCours).toBe(true);
        const { coule } = suivre(vue({ encours }, {}), T, null);
        expect(coule).toBe('t7');
        expect(suivre(vue({ encours }, { auRepos: true }), T, coule).enCours).toBe(false);
        const coupee = { ...encours, faits: 1 };
        expect(
            suivre(vue({ encours: tache({ rang: 0 }), attente: [coupee] }, { auRepos: true }), T, null).enCours,
        ).toBe(false);
    });

    it("signale l'arrêt demandé et la préparation manquée", () => {
        expect(suivre(vue({ encours: tache({ rang: 0 }) }, {}), T, null).arretDemande).toBe(true);
        const finies = [tache({ preparation: 7, etat: 'echouee', finiA: T })];
        expect(suivre(vue({ finies }), T, null).manquee?.preparation).toBe(7);
        expect(suivre(vue({ finies }), T + 3_600_000, null).manquee).toBeNull();
    });

    it("laisse redemander l'arrêt tant qu'il n'est pas confirmé", () => {
        const demande = suivre(vue({ attente: [tache({ rang: 0 })] }), T, null);
        expect(demande).toMatchObject({ enCours: false, arretDemande: true, arretUtile: true, arretManque: null });
        for (const etat of ['echouee', 'annulee'] as const) {
            const finies = [tache({ id: 't2', rang: 0, etat, finiA: T })];
            expect(suivre(vue({ finies }), T + 1000, null)).toMatchObject({
                arretManque: { id: 't2' },
                arretUtile: true,
            });
            // Redemandé, puis trop ancien pour décrire la machine d'aujourd'hui.
            expect(suivre(vue({ finies, encours: tache({ rang: 0 }) }), T, null).arretManque).toBeNull();
            expect(suivre(vue({ finies }), T + 3_600_000, null).arretManque).toBeNull();
        }
    });

    it("n'alerte plus d'un arrêt manqué si un autre a réussi, ou si la machine s'est mise au repos", () => {
        const manque = tache({ rang: 0, etat: 'echouee', finiA: T });
        const reussi = tache({ rang: 0, etat: 'faite', finiA: T + 1 });
        expect(suivre(vue({ finies: [reussi, manque] }), T + 2, null).arretUtile).toBe(false);
        const finies = [manque];
        expect(suivre(vue({ finies }, { auRepos: true, at: T - 1 }), T, null).arretManque).toBe(manque);
        expect(suivre(vue({ finies }, { auRepos: true, at: T + 1 }), T + 1, null).arretManque).toBeNull();
        expect(suivre(vue({ finies }, { at: T + 1 }), T + 1, null).arretManque).toBe(manque);
        const suivante = tache({ preparation: 7, creeA: T + 1 });
        expect(suivre(vue({ finies, attente: [suivante] }), T + 1, null).arretManque).toBeNull();
    });

    it('garde un arrêt pour un café parti dont le suivi est coupé, pas pour celui qui n’est jamais parti', () => {
        const partie = tache({ preparation: 7, etat: 'echouee', finiA: T });
        expect(suivre(vue({ finies: [partie] }), T, null)).toMatchObject({ arretUtile: true, boisson: 7 });
        const annulee = { ...partie, etat: 'annulee' as const };
        expect(suivre(vue({ finies: [annulee] }), T, null)).toMatchObject({ arretUtile: false, manquee: annulee });
        const arret = tache({ rang: 0, etat: 'faite', finiA: T + 1 });
        expect(suivre(vue({ finies: [arret, partie] }), T + 1, null)).toMatchObject({
            arretUtile: false,
            manquee: null,
        });
    });

    it('distingue une demande jamais partie d’une issue inconnue', () => {
        const perdue = tache({ etat: 'annulee', motif: 'muette', finiA: T });
        expect(suivre(vue({ finies: [perdue] }), T, null).nonPartie).toBe(perdue);
        expect(suivre(vue({ finies: [perdue], encours: tache({}) }), T, null).nonPartie).toBeNull();
        expect(suivre(vue({ finies: [tache({ etat: 'faite' }), perdue] }), T, null).nonPartie).toBeNull();
        expect(suivre(vue({ finies: [perdue] }), T + 3_600_000, null).nonPartie).toBeNull();
        const cafe = { ...perdue, preparation: 7 };
        expect(suivre(vue({ finies: [cafe] }), T, null)).toMatchObject({
            nonPartie: null,
            manquee: cafe,
            arretUtile: false,
        });
        expect(jamaisPartie(cafe)).toBe(true);
        expect(jamaisPartie({ ...cafe, etat: 'echouee' })).toBe(false);
        expect(jamaisPartie({ ...perdue, partie: true })).toBe(false);
    });

    it('dit le motif, sauf un code interne', () => {
        expect(direMotif(tache({ motif: 'suivi coupé.' }))).toBe(' Motif : suivi coupé.');
        expect(direMotif(tache({ motif: 'muette' }))).toBe('');
    });
});
