import { readFileSync } from 'node:fs';

import { expect, test } from 'vite-plus/test';

import { SessionAppareil, type Enveloppe } from './session.ts';

interface Vecteurs {
    echange: { cle_lan: string; random1: string; random2: string; time1: string; time2: string };
    client: { data: string; corps: string }[];
    device: { data: string; corps: string }[];
}

test('la machine simulée chiffre comme la version Node.js', () => {
    const { echange, client, device } = JSON.parse(
        readFileSync(new URL('../../fixtures/session.json', import.meta.url), 'utf8'),
    ) as Vecteurs;
    const session = new SessionAppareil({ cleLan: echange.cle_lan, ...echange });
    for (const { data, corps } of device) expect(session.encapsuler(data)).toEqual(JSON.parse(corps));
    client.forEach(({ data, corps }, n) => {
        expect(session.decapsuler(JSON.parse(corps) as Enveloppe)).toBe(`{"seq_no":${n},"data":${data}}`);
    });
});
