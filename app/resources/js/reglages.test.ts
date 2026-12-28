import { expect, it } from 'vite-plus/test';

import type { VueMachine } from './etat';
import { ecart, enClair, origine, reglagesEnCours, trier, type Reglage } from './reglages';

const reglage = (plus: Partial<Reglage> = {}): Reglage => ({
    addr: 50,
    cle: 'waterHardness',
    label: "Dureté de l'eau",
    value: 2,
    at: 1,
    source: 'propriété',
    min: 1,
    max: 4,
    supporte: true,
    ...plus,
});

it('nomme les échelles sans cacher le nombre', () => {
    expect(enClair({ cle: 'waterHardness' }, 4)).toBe('4 (très dure)');
    expect(enClair({ cle: 'temperature' }, 0)).toBe('0 (basse)');
    expect(enClair({ cle: 'autoOff' }, 3)).toBe('3');
    expect(enClair({ cle: 'temperature' }, 9)).toBe('9');
});

it('ne propose que ce que le modèle déclare', () => {
    const option = { cle: 'buzzer', label: 'Signal sonore', value: null, supporte: true };
    const chauffe = { ...option, cle: 'cupWarmer', label: 'Chauffe-tasses', supporte: false };
    const { proposes, absents } = trier([
        reglage({ supporte: false }),
        reglage({ addr: 62, label: 'Arrêt automatique' }),
        reglage({ addr: 63, label: 'Options', bits: [option, chauffe] }),
        reglage({ addr: 64, label: 'Autres', bits: [chauffe] }),
    ]);
    expect(proposes.map((r) => r.addr)).toEqual([62, 63]);
    expect(proposes[1]!.bits).toEqual([option]);
    expect(absents).toEqual(["Dureté de l'eau", 'Chauffe-tasses', 'Chauffe-tasses']);
});

it('ne prend pas une valeur envoyée pour une valeur lue', () => {
    const envoi = { addr: 50, value: 3 };
    const envoye = reglage({ value: 3, source: 'écrit (non relu)' });
    expect(origine(envoye)).toContain('pas encore relue');
    expect(ecart(envoi, envoye)).toBeNull();
    expect(ecart(envoi, reglage({ value: 3 }))).toBeNull();
    expect(ecart(envoi, reglage())).toContain('2 (moyenne)');
    expect(ecart(undefined, reglage())).toBeNull();
});

it('reconnaît un réglage en file', () => {
    const file = (label: string) => ({ file: { encours: null, attente: [{ label }] } }) as unknown as VueMachine;
    expect(reglagesEnCours(file('Réglages · relecture de « Arrêt automatique »'))).toBe(true);
    expect(reglagesEnCours(file('Profils · names'))).toBe(false);
});
