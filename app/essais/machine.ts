/**
 * Une machine simulée : elle répond à l'annonce du serveur, ouvre une session par visite, renvoie
 * l'écho de ce qu'elle reçoit, comme la vraie. Aucune donnée ne vient d'un appareil réel.
 */
import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import http from 'node:http';
import { setTimeout as dormir } from 'node:timers/promises';

import { SessionAppareil, type Enveloppe } from './session.ts';

export const CLE = 'Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=';
export const CLE_ID = 42;
const DSN = 'AC000W0TEST';

/** Entre deux visites. La vraie en fait une par annonce, bien plus lentement. */
const CADENCE = 50;

export const VEILLE = 4;
const PRETE = 2;

interface Fixture {
    modeles: Record<string, { ids: string; ingredients: string }>;
    /** Identifiant, puis noms de propriété des bornes, du profil 1 et du profil 2 en 4, 5 et 6. */
    boissons: Record<string, (string | number)[]>;
    composables: { valeur: string }[];
    proprietes: { nom: string; valeur: string }[];
}
interface Demande {
    data?: {
        cmds?: { cmd: { resource: string } }[];
        properties?: { property: { name: string; value: string } }[];
    };
}

const fixture = JSON.parse(readFileSync(new URL('../../fixtures/boissons.json', import.meta.url), 'utf8')) as Fixture;

/** Minimum, valeur et maximum de chaque ingrédient, par identifiant. */
const BORNES: Record<number, [number, number, number]> = {
    1: [20, 40, 180],
    2: [1, 3, 5],
    4: [0, 1, 2],
    8: [0, 0, 1],
    9: [50, 120, 300],
    12: [0, 0, 1],
    13: [1, 1, 3],
    15: [50, 150, 300],
    24: [1, 1, 1],
    25: [1, 1, 1],
    27: [0, 1, 4],
    28: [0, 2, 4],
    30: [0, 0, 1],
};
const COMPTEURS: [number, number][] = [
    [105, 12],
    [3000, 9105],
];

const mot = (v: number) => [(v >> 8) & 255, v & 255];
const long = (v: number) => [...mot(v >>> 16), ...mot(v)];
/** Les quantités tiennent sur deux octets, le reste sur un seul. */
const valeur = (ingredient: number, v: number) => ([1, 9, 15].includes(ingredient) ? mot(v) : [v]);

function crc(octets: number[]): number {
    let c = 0x1d0f;
    for (const o of octets) {
        const a = (((c << 8) | (c >>> 8)) & 0xffff) ^ o;
        const x = a ^ ((a & 0xff) >> 4);
        const y = x ^ ((x << 12) & 0xffff);
        c = y ^ (((y & 0xff) << 5) & 0xffff);
    }
    return c;
}

/** Une trame ECAM telle que la machine l'envoie, en base64. */
function trame(commande: number, fin: number, ...octets: number[]): string {
    const corps = [0xd0, octets.length + 5, commande, fin, ...octets];
    return Buffer.from([...corps, ...mot(crc(corps))]).toString('base64');
}

export interface Grain {
    nom: string;
    mouture: number;
    temperature: number;
    arome: number;
    visible: boolean;
}

/** Les propriétés des boissons du modèle 17055 : bornes, puis réglages des profils 1 et 2. */
function boissons(): Map<string, string> {
    const modele = fixture.modeles['17055'];
    if (!modele) throw new Error('modèle 17055 absent des fixtures');
    const listes = modele.ingredients.split(' ').map((l) => l.split(',').map(Number));
    const reelles = new Map(fixture.composables.map((c) => [Buffer.from(c.valeur, 'base64')[4], c.valeur]));
    const rendues = new Map<string, string>();
    modele.ids.split(' ').forEach((texte, rang) => {
        const [id, noms, ingredients] = [Number(texte), fixture.boissons[texte], listes[rang] ?? []];
        // Annoncée par le modèle, mais jamais décrite par la machine : le cas existe.
        if (!noms || id === 24) return;
        const bornes = ingredients.flatMap((i) => [i, ...(BORNES[i] ?? []).flatMap((v) => valeur(i, v))]);
        rendues.set(String(noms[4]), reelles.get(id) ?? trame(0xb0, 0xf0, id, ...bornes));
        for (const profil of [1, 2]) {
            const choisis = ingredients.flatMap((i) => [
                i,
                ...valeur(i, i === 1 ? 40 + 10 * profil : (BORNES[i]?.[1] ?? 0)),
            ]);
            rendues.set(String(noms[4 + profil]), trame(0xa6, 0xf0, profil, id, ...choisis));
        }
    });
    return rendues;
}

export class Machine {
    /** Les trames qui agissent, en hexadécimal, dans l'ordre reçu. */
    readonly agissent: string[] = [];
    /** Les propriétés lues par le serveur. */
    readonly lues: string[] = [];
    /** L'instant de chaque annonce du serveur. */
    readonly annonces: number[] = [];
    /** À `false`, elle prend l'annonce mais n'y répond jamais. */
    repond = true;
    /** À `true`, une boisson lancée se termine d'elle-même. */
    finit = false;
    coule = false;
    etat = PRETE;
    grainActif = 3;
    espressos = 2;
    readonly grains = new Map<number, Grain>([
        [0, { nom: '', mouture: 1, temperature: 0, arome: 1, visible: false }],
        [1, { nom: 'Maison', mouture: 4, temperature: 3, arome: 3, visible: true }],
        [2, { nom: 'Brésil', mouture: 5, temperature: 3, arome: 4, visible: true }],
        [3, { nom: 'Éthiopie Moka', mouture: 4, temperature: 2, arome: 3, visible: true }],
        [4, { nom: 'Vieux', mouture: 3, temperature: 1, arome: 2, visible: false }],
        [5, { nom: 'Déca', mouture: 4, temperature: 3, arome: 2, visible: true }],
    ]);

    #serveur: string;
    #appareil: http.Server;
    #boucle: Promise<void> | null = null;
    #arretee = false;
    #etape = 0;
    #pourcent = 0;
    // La première valeur d'un nom est la bonne : les suivantes sont des cas abîmés.
    #proprietes = new Map([
        ...fixture.proprietes.toReversed().map((p): [string, string] => [p.nom, p.valeur]),
        ...boissons(),
    ]);

    /** `portServeur` : où le serveur attend la machine. `port` : où elle reçoit ses annonces. */
    constructor(portServeur: number, port: number) {
        this.#serveur = `http://127.0.0.1:${portServeur}/local_lan/`;
        this.#appareil = http
            .createServer((requete, reponse) => {
                requete.resume();
                const annonce = requete.url === '/local_reg.json';
                if (annonce) this.annonces.push(Date.now());
                if (!this.repond) return;
                const corps = annonce ? '' : JSON.stringify({ registered: 1, host_symname: DSN });
                reponse.writeHead(annonce ? 202 : 200, { 'Content-Length': corps.length }).end(corps);
                if (annonce) this.#boucle ??= this.#vivre();
            })
            .listen(port, '127.0.0.1');
    }

    async arreter(): Promise<void> {
        this.#arretee = true;
        this.#appareil.close();
        this.#appareil.closeAllConnections();
        await this.#boucle;
    }

    async #vivre(): Promise<void> {
        for (let n = 1; !this.#arretee; n++) {
            try {
                const session = await this.#ouvrir();
                await this.#visiter(session);
                if (this.coule && n % 8 === 0) {
                    this.#avancer();
                    await this.#direEtat(session);
                }
            } catch (e) {
                // Le serveur s'arrête avant elle : une visite peut alors échouer.
                if (!this.#arretee) console.error('machine simulée :', e);
                await dormir(500);
            }
            await dormir(CADENCE);
        }
    }

    #avancer(): void {
        this.#pourcent = Math.min(99, this.#pourcent + 7);
        this.#etape = this.#pourcent > 30 ? 11 : 4;
        if (this.finit && this.#pourcent === 99) [this.coule, this.#etape, this.#pourcent] = [false, 0, 0];
    }

    async #appeler(method: string, chemin: string, body?: string): Promise<string> {
        const reponse = await fetch(this.#serveur + chemin, { method, ...(body && { body }) });
        if (!reponse.ok) throw new Error(`${chemin} : ${reponse.status}`);
        return reponse.text();
    }

    async #ouvrir(): Promise<SessionAppareil> {
        const [random1, time1] = [randomBytes(8).toString('hex'), Math.floor(Date.now() / 1000)];
        const demande = { ver: 1, proto: 1, key_id: CLE_ID, random_1: random1, time_1: time1 };
        const rendu = await this.#appeler('POST', 'key_exchange.json', JSON.stringify({ key_exchange: demande }));
        // Les chiffres exacts entrent dans la dérivation : pas de passage par un nombre.
        const [, time2 = ''] = /"time_2"\s*:\s*"?(-?\d+)/.exec(rendu) ?? [];
        const { random_2: random2 } = JSON.parse(rendu) as { random_2: string };
        return new SessionAppareil({ cleLan: CLE, random1, random2, time1: String(time1), time2 });
    }

    async #pousser(session: SessionAppareil, name: string, value: string): Promise<void> {
        const corps = session.encapsuler(JSON.stringify({ properties: [{ property: { name, value } }] }));
        const accuse = await this.#appeler('POST', 'property/datapoint.json', JSON.stringify(corps));
        session.decapsuler(JSON.parse(accuse) as Enveloppe);
    }

    #direEtat(session: SessionAppareil): Promise<void> {
        const octets = [this.etat, 0, 1, 0, 0, 7, this.#etape, this.#pourcent, 0, 0, 0, 0, 0, 0];
        return this.#pousser(session, 'd302_monitor', trame(0x75, 0xf0, ...octets));
    }

    async #visiter(session: SessionAppareil): Promise<void> {
        const recu = JSON.parse(await this.#appeler('GET', 'commands.json')) as Enveloppe;
        const { data } = JSON.parse(session.decapsuler(recu)) as Demande;
        const nom = data?.cmds?.[0]?.cmd.resource.split('name=')[1];
        if (nom) {
            this.lues.push(nom);
            await this.#pousser(session, nom, nom.startsWith('d260_') ? this.#synchro() : this.#propriete(nom));
            return;
        }
        const ecrite = data?.properties?.[0]?.property;
        if (ecrite?.name !== 'data_request') return;
        await this.#pousser(session, 'data_request', ecrite.value);
        const octets = Buffer.from(ecrite.value, 'base64');
        await this.#recevoir(session, octets.subarray(0, octets.readUInt8(1) + 1));
    }

    #propriete(nom: string): string {
        return this.#proprietes.get(nom) ?? '';
    }

    async #recevoir(session: SessionAppareil, t: Buffer): Promise<void> {
        const [commande, cible, detail] = [t.readUInt8(2), t.readUInt8(4), t.readUInt8(5)];
        switch (commande) {
            case 0x75:
                return this.#direEtat(session);
            case 0xa2: {
                const suite = COMPTEURS.filter(([n]) => n >= t.readUInt16BE(4)).slice(0, t.readUInt8(6));
                const octets = suite.flatMap(([n, v]) => [...mot(n), ...long(v)]);
                return this.#pousser(session, 'data_response', trame(0xa2, 0x0f, ...octets));
            }
            case 0xba:
                return this.#pousser(session, `d25${cible}_beansystem_${cible}`, this.#grain(cible));
            // Lectures que cette machine laisse sans réponse.
            case 0x95:
            case 0xa3:
                return undefined;
        }
        const hexa = t.toString('hex');
        // Le profil actif accompagne chaque présence, et un arrêt est redit : ce n'est rien de nouveau.
        if (commande === 0xa9 || (commande === 0x83 && detail === 2 && hexa === this.agissent.at(-1))) return undefined;
        this.agissent.push(hexa);
        if (commande === 0xb9) this.grainActif = cible;
        if (commande === 0xbb) this.#ecrireGrain(t);
        if (commande === 0x83) [this.coule, this.#etape, this.#pourcent] = [detail === 1, detail === 1 ? 4 : 0, 0];
        if (commande === 0x84) this.etat = cible === 2 ? PRETE : VEILLE;
        if (commande === 0x83 || commande === 0x84) await this.#direEtat(session);
    }

    #synchro(): string {
        const mots = [44, 6363, 9058, 9300, this.grainActif, this.espressos, 0, 0, 0, 0];
        return trame(0xa1, 0x0f, ...mot(500), ...mots.flatMap(long));
    }

    #grain(n: number): string {
        const g = this.grains.get(n);
        if (!g) return '';
        const nom = Array.from({ length: 20 }, (_, i) => mot(g.nom.charCodeAt(i) || 0)).flat();
        const actif = Number(this.grainActif === n);
        return trame(0xba, 0xf0, n, ...nom, g.mouture, g.temperature, g.arome, 0, Number(g.visible), actif);
    }

    #ecrireGrain(t: Buffer): void {
        const lettres = Array.from({ length: 20 }, (_, i) => t.readUInt16BE(5 + 2 * i)).filter(Boolean);
        this.grains.set(t.readUInt8(4), {
            nom: String.fromCharCode(...lettres),
            mouture: t.readUInt8(45),
            temperature: t.readUInt8(46),
            arome: t.readUInt8(47),
            visible: t.readUInt8(49) === 1,
        });
        this.espressos = 0;
    }
}
