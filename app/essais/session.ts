/** Le bout « appareil » de la session LAN Ayla ; l'autre bout est dans `coffeelink-core/src/session.rs`. */
import { createCipheriv, createDecipheriv, createHmac } from 'node:crypto';

export interface Echange {
    /** La chaîne base64 telle quelle : ses caractères sont la clé, elle ne se décode pas. */
    cleLan: string;
    random1: string;
    random2: string;
    time1: string;
    time2: string;
}

export interface Enveloppe {
    enc: string;
    sign: string;
}

const BLOC = 16;

const hmac = (cle: string | Buffer, octets: Buffer) => createHmac('sha256', cle).update(octets).digest();

function cles(cleLan: string, graine: string) {
    const deriver = (marque: string) => {
        const g = Buffer.from(graine + marque);
        return hmac(cleLan, Buffer.concat([hmac(cleLan, g), g]));
    };
    return { signature: deriver('0'), chiffre: deriver('1'), iv: deriver('2').subarray(0, BLOC) };
}

export class SessionAppareil {
    #sortant;
    #entrant;
    #chiffreur;
    #dechiffreur;
    #numero = 0;

    constructor({ cleLan, random1, random2, time1, time2 }: Echange) {
        this.#entrant = cles(cleLan, random1 + random2 + time1 + time2);
        this.#sortant = cles(cleLan, random2 + random1 + time2 + time1);
        // Un seul flux CBC par sens, pour toute la session : chaque message dépend des précédents.
        this.#chiffreur = createCipheriv('aes-256-cbc', this.#sortant.chiffre, this.#sortant.iv).setAutoPadding(false);
        this.#dechiffreur = createDecipheriv('aes-256-cbc', this.#entrant.chiffre, this.#entrant.iv);
        this.#dechiffreur.setAutoPadding(false);
    }

    encapsuler(data: string): Enveloppe {
        const clair = Buffer.from(`{"seq_no":${this.#numero++},"data":${data}}`);
        const sign = hmac(this.#sortant.signature, clair).toString('base64');
        // Au moins un zéro de remplissage, même sur un multiple de 16.
        const rempli = Buffer.alloc((Math.floor(clair.length / BLOC) + 1) * BLOC);
        clair.copy(rempli);
        return { enc: this.#chiffreur.update(rempli).toString('base64'), sign };
    }

    /** Rend le JSON intérieur, `{seq_no, data}`. */
    decapsuler({ enc, sign }: Enveloppe): string {
        const rempli = this.#dechiffreur.update(Buffer.from(enc, 'base64'));
        const clair = rempli.subarray(0, rempli.findLastIndex((o) => o !== 0) + 1);
        if (hmac(this.#entrant.signature, clair).toString('base64') !== sign) throw new Error('signature invalide');
        return clair.toString('utf8');
    }
}
