/** Un serveur, sa machine simulée et un onglet, sur des ports à eux : les scénarios tournent ensemble. */
import { spawn, type ChildProcess } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { once } from 'node:events';
import { existsSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as dormir } from 'node:timers/promises';

import type { Browser, Page } from 'puppeteer-core';

import { CLE, CLE_ID, Machine } from './machine.ts';

const APP = join(import.meta.dirname, '..');
const PHOTOS = join(APP, 'storage/essais');
const BINAIRE = join(
    process.env['CARGO_TARGET_DIR'] ?? join(APP, '../target'),
    'debug',
    process.platform === 'win32' ? 'coffeelink.exe' : 'coffeelink',
);

/** Rien n'écoute à cette adresse : aucun essai ne peut joindre le compte De'Longhi. */
const NULLE_PART = 'http://127.0.0.1:9';

export interface Serveur {
    url: string;
    machine: Machine;
    journal: () => string;
    arreter: () => Promise<void>;
}

/** Démarre le serveur compilé face à une machine simulée. `rang` décale les ports. */
export async function demarrer(rang: number, commandes = true): Promise<Serveur> {
    if (!existsSync(BINAIRE)) throw new Error('serveur absent : lancer `cargo build -p coffeelink`');
    if (!existsSync(join(APP, 'public/build/manifest.json'))) throw new Error('interface absente : `npm run build`');
    const [port, portMachine, portAppareil] = [8300 + rang, 3300 + rang, 3380 + rang];
    const url = `http://127.0.0.1:${port}`;
    const machine = new Machine(portMachine, portAppareil);
    const processus: ChildProcess = spawn(BINAIRE, [], {
        cwd: APP,
        // Tout est donné : un `app/.env` présent sur le poste ne doit rien décider ici.
        env: {
            ...process.env,
            APP_KEY: `base64:${randomBytes(32).toString('base64')}`,
            APP_ENV: 'production',
            APP_DEBUG: 'false',
            APP_URL: url,
            SESSION_DRIVER: 'cookie',
            CACHE_STORE: 'memory',
            LOG_CHANNEL: 'stderr',
            SERVER_HOST: '127.0.0.1',
            SERVER_PORT: String(port),
            ALLOWED_HOSTS: '',
            DATABASE_FILE: ':memory:',
            COFFEELINK_COMMANDES: String(commandes),
            COFFEELINK_SERVER_IP: '127.0.0.1',
            COFFEELINK_DEVICE_PORT: String(portMachine),
            MACHINE_IP: '127.0.0.1',
            MACHINE_SOURCE_IP: '127.0.0.1',
            MACHINE_PORT: String(portAppareil),
            MACHINE_DSN: '',
            MACHINE_GENERATION: 'classic',
            LANIP_KEY: CLE,
            LANIP_KEY_ID: String(CLE_ID),
            GIGYA_URL: NULLE_PART,
            AYLA_USER_URL: NULLE_PART,
            AYLA_DEVICE_URL: NULLE_PART,
            AYLA_TOKEN: '',
        },
    });
    let journal = '';
    for (const flux of [processus.stdout, processus.stderr]) flux?.on('data', (d) => (journal += String(d)));
    const fini = once(processus, 'exit');
    const arreter = async () => {
        processus.kill();
        await Promise.all([machine.arreter(), fini]);
    };
    for (let essai = 0; ; essai++) {
        // Un port déjà pris ferait répondre un autre serveur : c'est le nôtre qui doit vivre.
        if (processus.exitCode !== null || essai > 100) {
            await arreter();
            throw new Error(`le serveur n'a pas démarré :\n${journal.slice(-1500)}`);
        }
        const pret = await fetch(`${url}/up`).then(
            (r) => r.ok,
            () => false,
        );
        if (pret && processus.exitCode === null) break;
        await dormir(100);
    }
    return { url, machine, journal: () => journal, arreter };
}

type Condition = () => unknown;

export class Essai {
    readonly nom: string;
    readonly page: Page;
    readonly machine: Machine;
    echecs = 0;
    #serveur: Serveur;
    #photos: boolean;
    #console: string[] = [];
    #debut = Date.now();

    constructor(nom: string, page: Page, serveur: Serveur, photos: boolean) {
        [this.nom, this.page, this.machine] = [nom, page, serveur.machine];
        [this.#serveur, this.#photos] = [serveur, photos];
        page.on('console', (m) => {
            if (['error', 'warn'].includes(m.type())) this.#console.push(m.text().slice(0, 400));
        });
        page.on('pageerror', (e) => this.#console.push(String(e)));
    }

    ok(quoi: string, vrai: unknown, detail?: unknown): void {
        const ligne = `${this.nom}, ${Math.round((Date.now() - this.#debut) / 1000)} s : ${quoi}`;
        if (vrai) {
            console.log(`ok    ${ligne}`);
            return;
        }
        this.echecs++;
        console.log(`ÉCHEC ${ligne}`, detail ?? '');
    }

    /** Attend que la condition devienne vraie : jamais de durée fixe à deviner. */
    async verifier(quoi: string, condition: Condition, delai = 15_000): Promise<void> {
        const fin = Date.now() + delai;
        let vrai = await condition();
        while (!vrai && Date.now() < fin) {
            await dormir(50);
            vrai = await condition();
        }
        this.ok(quoi, vrai, `toujours faux après ${delai} ms`);
        if (!vrai) await this.photo(`echec-${this.echecs}`, true);
    }

    /** Rien de plus ne doit arriver à la machine pendant ce temps. */
    async rienDePlus(quoi: string, attendues: number, delai = 1500): Promise<void> {
        await dormir(delai);
        this.ok(quoi, this.machine.agissent.length === attendues, this.machine.agissent);
    }

    aller(chemin: string) {
        return this.page.goto(this.#serveur.url + chemin, { waitUntil: 'load' });
    }

    async api<T>(chemin: string, corps?: object): Promise<{ status: number; corps: T }> {
        const envoi = corps && {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(corps),
        };
        const r = await fetch(`${this.#serveur.url}/api/${chemin}`, envoi);
        return { status: r.status, corps: (await r.json()) as T };
    }

    /** Vrai quand plus aucune demande n'attend la machine. */
    fileVide = async (): Promise<boolean> => {
        const { corps } = await this.api<{ machines: { file: { total: number } }[] }>('status');
        return corps.machines[0]?.file.total === 0;
    };

    texte(selecteur = 'body'): Promise<string> {
        return this.page.$eval(selecteur, (e) => (e as HTMLElement).innerText).catch(() => '');
    }

    voir(texte: string, delai?: number): Promise<void> {
        return this.verifier(`« ${texte} » affiché`, async () => (await this.texte()).includes(texte), delai);
    }

    /** Un bouton par son nom accessible, tel qu'un lecteur d'écran l'annonce. */
    nomme(nom: string, dans = '') {
        return `${dans} ::-p-aria([name="${nom}"][role="button"])`.trim();
    }

    /** Attend que l'élément soit là, immobile et actif, puis clique. */
    async clic(nom: string, dans = ''): Promise<void> {
        await this.cliquer(this.nomme(nom, dans));
    }

    async cliquer(selecteur: string): Promise<void> {
        // Un bouton grisé ou en attente avalerait le clic sans rien dire.
        const pret = (e: Element) => !['aria-disabled', 'aria-busy'].some((a) => e.getAttribute(a) === 'true');
        await this.page.locator(selecteur).filter(pret).setTimeout(15_000).click();
    }

    /** Répond à la question posée ; elle doit se fermer avant la suite. */
    async confirmer(action: string): Promise<void> {
        await this.clic(action, '[role=alertdialog]');
        await this.page.waitForSelector('[role=alertdialog]', { hidden: true, timeout: 15_000 });
    }

    async saisir(selecteur: string, valeur: string): Promise<void> {
        await this.page.locator(selecteur).click({ count: 3 });
        await this.page.keyboard.type(valeur);
        await this.page.keyboard.press('Tab');
    }

    async inactif(nom: string): Promise<boolean> {
        const bouton = await this.page.waitForSelector(this.nomme(nom), { timeout: 15_000 });
        return (
            (await bouton?.evaluate(
                (b) => b.getAttribute('aria-disabled') === 'true' || (b as HTMLButtonElement).disabled,
            )) ?? false
        );
    }

    /** Téléphone, en sombre. Aucune page ne doit déborder. */
    async telephone(): Promise<void> {
        await this.page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: 'dark' }]);
        await this.page.setViewport({ width: 390, height: 844, isMobile: true, hasTouch: true });
        await this.verifier('tient dans 390 px', () =>
            this.page.evaluate(() => innerWidth === 390 && document.documentElement.scrollWidth <= innerWidth),
        );
    }

    async photo(nom: string, toujours = this.#photos): Promise<void> {
        if (!toujours) return;
        mkdirSync(PHOTOS, { recursive: true });
        await this.page.screenshot({ path: join(PHOTOS, `${this.nom}-${nom}.png`), fullPage: true });
    }

    async terminer(): Promise<void> {
        const etat = JSON.stringify((await this.api('status')).corps);
        this.ok('clé LAN jamais montrée', !(etat + this.#serveur.journal()).includes(CLE));
        this.ok('console du navigateur vide', this.#console.length === 0, this.#console);
    }
}

export type Scenario = (e: Essai) => Promise<void>;

/** Rend le nombre d'échecs. */
export async function essayer(
    navigateur: Browser,
    { nom, rang, commandes, scenario }: { nom: string; rang: number; commandes: boolean; scenario: Scenario },
    photos: boolean,
): Promise<number> {
    const serveur = await demarrer(rang, commandes);
    const contexte = await navigateur.createBrowserContext();
    const page = await contexte.newPage();
    const essai = new Essai(nom, page, serveur, photos);
    try {
        await page.setViewport({ width: 1280, height: 1000 });
        await scenario(essai);
        await essai.terminer();
    } catch (e) {
        essai.ok('déroulement', false, e);
        await essai.photo('arret', true).catch(() => undefined);
        console.log(serveur.journal().slice(-1500));
    } finally {
        await contexte.close();
        await serveur.arreter();
    }
    return essai.echecs;
}
