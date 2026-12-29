import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { appeler, dater, daterInitial, journalCommun, recaler, suivre, type Ligne, type Tache, type Vue } from './etat';

const ligne = (id: number, at: number): Ligne => ({
    id,
    at,
    sens: 'entrant',
    sujet: 's',
    resume: 'r',
    repetitions: 1,
});
const TACHE: Tache = {
    id: 't1',
    label: 'Lecture',
    rang: 2,
    partie: false,
    etat: 'attente',
    total: 3,
    faits: 0,
    motif: null,
    creeA: 995_000,
    demarreA: null,
    finiA: null,
};
const MACHINE = {
    id: 'm1',
    label: null,
    probleme: null,
    dsn: null,
    ecouteJusqua: 1_300_000,
    sessionDepuis: null,
    dernierContact: 990_000,
    monitor: null,
    file: { encours: { ...TACHE, demarreA: 996_000 }, attente: [TACHE], finies: [], total: 2 },
    enregistrements: 0,
    journal: [ligne(2, 995_000)],
};
const VUE: Vue = {
    maintenant: 1_000_000,
    port: 3000,
    commandes: false,
    journal: [ligne(3, 995_000), ligne(1, 900_000)],
    machines: [MACHINE, { ...MACHINE, id: 'm2', label: 'Bureau', journal: [ligne(4, 999_000)] }],
};

test("une horloge décalée ne change ni la durée restante ni l'âge d'un événement", () => {
    for (const ici of [1_000_000, 1_900_000, 400_000]) {
        const vue = recaler(VUE, ici);
        expect(ici - vue.journal[0]!.at).toBe(5_000);
        for (const machine of vue.machines) {
            expect(machine.ecouteJusqua! - ici).toBe(300_000);
            expect(ici - machine.dernierContact!).toBe(10_000);
            expect(machine.sessionDepuis).toBeNull();
            expect(ici - machine.file.encours!.demarreA!).toBe(4_000);
            expect(ici - machine.file.attente[0]!.creeA).toBe(5_000);
            expect(machine.file.attente[0]!.finiA).toBeNull();
        }
    }
});

test("un état ressorti de l'historique garde son âge", () => {
    // Avant tout état reçu, celui de la page est supposé neuf.
    expect(daterInitial(VUE, 1_600_000).machines[0]!.dernierContact).toBe(1_590_000);
    dater(VUE, 1_000_500);
    expect(1_600_500 - daterInitial(VUE, 1_600_500).machines[0]!.dernierContact!).toBe(610_000);
});

test("les journaux se fondent dans l'ordre et disent d'où vient chaque ligne", () => {
    expect(journalCommun(VUE).map((l) => [l.id, l.qui])).toEqual([
        [4, 'Bureau'],
        [3, 'Serveur'],
        [2, 'Machine'],
        [1, 'Serveur'],
    ]);
});

class FauxFlux extends EventTarget {
    static readonly CLOSED = 2;
    static ouverts: FauxFlux[] = [];
    readyState = 0;
    constructor() {
        super();
        FauxFlux.ouverts.push(this);
    }
    close() {
        this.readyState = 2;
    }
    echouer(etat: number) {
        this.readyState = etat;
        this.dispatchEvent(new Event('error'));
    }
}

const page = Object.assign(new EventTarget(), { hidden: false });

beforeEach(() => {
    vi.useFakeTimers();
    FauxFlux.ouverts = [];
    page.hidden = false;
    vi.stubGlobal('EventSource', FauxFlux);
    vi.stubGlobal('document', page);
});
afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

test('un flux refusé est rouvert, de plus en plus tard ; une simple coupure est laissée au navigateur', () => {
    const arreter = suivre(vi.fn(), vi.fn());
    FauxFlux.ouverts[0]!.echouer(0);
    vi.advanceTimersByTime(60_000);
    expect(FauxFlux.ouverts).toHaveLength(1);

    FauxFlux.ouverts[0]!.echouer(2);
    vi.advanceTimersByTime(1_000);
    expect(FauxFlux.ouverts).toHaveLength(2);
    FauxFlux.ouverts[1]!.echouer(2);
    vi.advanceTimersByTime(1_000);
    expect(FauxFlux.ouverts).toHaveLength(2);
    vi.advanceTimersByTime(1_000);
    expect(FauxFlux.ouverts).toHaveLength(3);

    FauxFlux.ouverts[2]!.echouer(2);
    arreter();
    vi.advanceTimersByTime(60_000);
    expect(FauxFlux.ouverts).toHaveLength(3);
});

test("un état n'est confirmé que par le flux, sans alarme avant un délai", () => {
    const brancher = vi.fn();
    const arreter = suivre(vi.fn(), brancher);
    const [flux] = FauxFlux.ouverts;
    flux!.dispatchEvent(new Event('open'));
    vi.advanceTimersByTime(2_000);
    expect(brancher).not.toHaveBeenCalled();
    vi.advanceTimersByTime(2_000);
    expect(brancher).toHaveBeenLastCalledWith(false);
    flux!.dispatchEvent(new MessageEvent('etat', { data: JSON.stringify(VUE) }));
    expect(brancher).toHaveBeenLastCalledWith(true);
    vi.advanceTimersByTime(60_000);
    expect(brancher).toHaveBeenCalledTimes(2);
    arreter();
});

test('un onglet masqué ferme son flux et le rouvre à son retour', () => {
    const arreter = suivre(vi.fn(), vi.fn());
    page.hidden = true;
    page.dispatchEvent(new Event('visibilitychange'));
    expect(FauxFlux.ouverts[0]!.readyState).toBe(2);
    page.hidden = false;
    page.dispatchEvent(new Event('visibilitychange'));
    expect(FauxFlux.ouverts).toHaveLength(2);
    arreter();
});

test('un refus du serveur garde sa phrase, une panne en a une', async () => {
    const repondre = vi.fn();
    vi.stubGlobal('fetch', repondre);
    repondre.mockResolvedValueOnce(Response.json({ error: 'port fermé' }, { status: 409 }));
    await expect(appeler('ecoute', 'm 1', { method: 'POST' })).rejects.toThrow('port fermé');
    expect(repondre).toHaveBeenLastCalledWith('/api/ecoute?machine=m%201', expect.objectContaining({ method: 'POST' }));
    repondre.mockResolvedValueOnce(Response.json({ message: 'Trop de demandes' }, { status: 429 }));
    await expect(appeler('stats', 'm1')).rejects.toThrow('Trop de demandes');
    repondre.mockResolvedValueOnce(new Response('<html>', { status: 502 }));
    await expect(appeler('stats', 'm1')).rejects.toThrow('Le serveur ne répond pas.');
});
