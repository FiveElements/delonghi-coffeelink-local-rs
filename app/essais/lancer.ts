/**
 * Joue les scénarios de navigateur, tous ensemble, contre une machine simulée.
 *
 *   npm run essais                 compile, puis joue tout
 *   node essais/lancer.ts grains   un seul scénario, sans recompiler ; --photos garde les captures
 *   npm run simulateur             le serveur et sa machine simulée, à essayer à la main
 */
import { parseArgs } from 'node:util';

import { launch } from 'puppeteer-core';

import { demarrer, essayer, type Scenario } from './banc.ts';
import { boissons } from './boissons.ts';
import { grains } from './grains.ts';
import { lectureSeule } from './lecture-seule.ts';

const SCENARIOS: Record<string, { commandes: boolean; scenario: Scenario }> = {
    boissons: { commandes: true, scenario: boissons },
    grains: { commandes: true, scenario: grains },
    'lecture-seule': { commandes: false, scenario: lectureSeule },
};

const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { photos: { type: 'boolean', default: false }, libre: { type: 'boolean', default: false } },
});

if (values.libre) {
    const { url, machine } = await demarrer(0);
    machine.finit = true;
    console.log(`Machine simulée branchée : ${url} — Ctrl+C pour arrêter.`);
} else {
    const inconnus = positionals.filter((nom) => !(nom in SCENARIOS));
    if (inconnus.length) throw new Error(`scénario inconnu : ${inconnus.join(', ')}`);
    const debut = Date.now();
    // Le Chrome installé sur le poste, ou celui que désigne `CHROME`.
    const chrome = process.env['CHROME'];
    const navigateur = await launch(chrome ? { executablePath: chrome } : { channel: 'chrome' });
    try {
        const choisis = Object.entries(SCENARIOS)
            .map(([nom, s], i) => ({ nom, rang: i + 1, ...s }))
            .filter(({ nom }) => !positionals.length || positionals.includes(nom));
        const echecs = await Promise.all(choisis.map((s) => essayer(navigateur, s, values.photos)));
        const total = echecs.reduce((a, b) => a + b, 0);
        console.log(`${total ? `${total} échec(s)` : 'tout est bon'}, ${Math.round((Date.now() - debut) / 1000)} s`);
        process.exitCode = total ? 1 : 0;
    } finally {
        await navigateur.close();
    }
}
