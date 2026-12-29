import type { Essai } from './banc.ts';

/** Le bouton d'une fiche, retrouvée par son titre. */
const surFiche = (titre: string, bouton: string) =>
    `::-p-xpath(//h3[.="${titre}"]/ancestor::*[.//button][1]//button[normalize-space()="${bouton}"])`;

const NOM = 'dialog[open] input[type=text]';

/** Le serveur tient 20 s de présence après une écriture, puis relit : c'est ce qui fait durer ce scénario. */
const RELECTURE = 45_000;

/** Lire les profils, en activer un, le régler, l'affiner, puis passer par une configuration gardée. */
export async function grains(e: Essai): Promise<void> {
    const { machine, page } = e;
    const { agissent } = machine;
    const lire = async () => {
        const avant = machine.lues.length;
        await e.clic('Lire les profils');
        // La synchronisation se lit en dernier, après les profils.
        await e.verifier('la machine est interrogée', () => machine.lues.length > avant);
        await e.verifier('les profils sont lus', e.fileVide, RELECTURE);
    };
    await e.aller('/grains');
    await e.voir('Aucun profil lu');
    await lire();
    for (const nom of ['Brésil', 'Éthiopie Moka', 'Supprimé', 'Interrupteur de la fonction']) await e.voir(nom);
    await e.voir('encore ');
    e.ok('lire ne déclenche rien', agissent.length === 0, agissent);
    await e.photo('profils');

    await e.cliquer(surFiche('Brésil', 'Activer'));
    await e.confirmer('Annuler');
    await e.rienDePlus('annuler ne déclenche rien', 0, 500);
    await e.cliquer(surFiche('Brésil', 'Activer'));
    await e.confirmer('Activer');
    await e.verifier('le profil est activé', () => machine.grainActif === 2);
    await e.verifier('puis relu', e.fileVide, RELECTURE);

    await e.cliquer(surFiche('Brésil', 'Régler'));
    await e.saisir(NOM, 'Brésil Santos éà trop long');
    await page.focus('dialog[open] [role=slider]');
    await page.keyboard.press('ArrowRight');
    await e.clic('Écrire dans la machine', 'dialog[open]');
    await e.confirmer('Annuler');
    e.ok('la saisie survit à une annulation', (await page.$eval(NOM, (i) => i.value)) !== '');
    await e.clic('Écrire dans la machine', 'dialog[open]');
    await e.confirmer('Écrire');
    await e.verifier('le profil est écrit, nom coupé à 20 lettres', () => {
        const ecrit = machine.grains.get(2);
        return ecrit?.nom === 'Brésil Santos éà tro' && ecrit.mouture === 6 && ecrit.temperature === 3;
    });
    await e.voir('mouture 6, température 3', RELECTURE);
    await e.verifier('puis relu', e.fileVide, RELECTURE);

    machine.espressos = 6;
    await lire();
    const avant = agissent.length;
    await e.cliquer(surFiche('Brésil Santos éà tro', 'Affiner'));
    await e.voir('mesuré 9 s');
    await e.clic('Suivant', 'dialog[open]');
    await e.clic('Suivant', 'dialog[open]');
    await e.clic('Calculer', 'dialog[open]');
    await e.clic('Reprendre ces valeurs', 'dialog[open]');
    await page.waitForSelector(e.nomme('Écrire dans la machine', 'dialog[open]'));
    e.ok("l'affinage n'écrit rien de lui-même", agissent.length === avant, agissent.slice(avant));
    await e.photo('affinage');
    await page.keyboard.press('Escape');
    await page.waitForSelector('dialog[open]', { hidden: true });

    await e.clic('Nouvelle configuration');
    await e.clic('Suivant', 'dialog[open]');
    await e.clic('Proposer un réglage', 'dialog[open]');
    await e.saisir(NOM, 'Kenya');
    await e.clic('Créer', 'dialog[open]');
    await e.cliquer(surFiche('Kenya', 'Ouvrir'));
    await e.clic('4 : Vieux', 'dialog[open]');
    await e.confirmer('Écrire');
    await e.verifier('la configuration va dans la machine', () => {
        const ecrit = machine.grains.get(4);
        return ecrit?.nom === 'Kenya' && ecrit.visible;
    });
    await e.verifier('puis relue', e.fileVide, RELECTURE);

    await e.cliquer(surFiche('Déca', 'Régler'));
    await e.clic('Supprimer de la machine', 'dialog[open]');
    await e.confirmer('Supprimer');
    await e.verifier('le profil est masqué, nom gardé', () => {
        const masque = machine.grains.get(5);
        return masque?.nom === 'Déca' && !masque.visible;
    });
    await e.verifier('puis relu', e.fileVide, RELECTURE);

    await e.telephone();
    await e.cliquer(surFiche('Maison', 'Régler'));
    await e.verifier('la fenêtre tient dans 390 px', () =>
        page.$eval('dialog[open]', (d) => d.scrollWidth <= d.clientWidth + 1),
    );
    await e.photo('telephone');
}
