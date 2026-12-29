import type { Essai } from './banc.ts';
import { VEILLE } from './machine.ts';

interface Recettes {
    recipes: { recipe: { name: string; params: { id: number; value: number }[] } }[];
}

const CAFE = 1;

/** Lire, préparer, arrêter, garder une recette, éteindre et rallumer. */
export async function boissons(e: Essai): Promise<void> {
    const { machine, page } = e;
    const { agissent } = machine;
    await e.aller('/boissons');
    await e.photo('vide');
    await e.clic('Lire sur la machine');
    await e.verifier('la lecture commence', () => machine.lues.length > 0);
    await e.verifier('la lecture finit', e.fileVide, 60_000);
    const { corps } = await e.api<{ model: { fallback: boolean } }>('beverages?profile=1');
    e.ok('modèle lu', !corps.model.fallback, corps.model);
    e.ok('lire ne déclenche rien', agissent.length === 0, agissent);
    await e.photo('lues');

    await e.clic('Préparer Espresso');
    await page.waitForSelector('[role=alertdialog]');
    e.ok('rien ne part avant la confirmation', agissent.length === 0);
    await e.confirmer('Préparer');
    await e.verifier('la préparation part', () => machine.coule);
    await e.voir('%');
    e.ok('une autre préparation est bloquée', await e.inactif('Préparer Café'));
    await e.photo('progression');
    await page.evaluate(() => scrollTo(0, 1500));
    e.ok(
        "l'arrêt reste sous la main en défilant",
        await page.$eval(e.nomme('Arrêter la préparation'), (b) => {
            const r = b.getBoundingClientRect();
            return b.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
        }),
    );
    await e.rienDePlus('une seule trame envoyée', 1);

    await e.clic('Régler Cappuccino');
    await e.clic('Arrêter la préparation', 'dialog[open]');
    await e.confirmer('Arrêter');
    await e.verifier("l'arrêt part", () => !machine.coule);
    e.ok("l'éditeur survit à un arrêt", await page.$('dialog[open]'));

    const lues = async () => (await e.api<Recettes>('recipes')).corps.recipes.map((r) => r.recipe);
    await e.saisir('dialog[open] ::-p-aria([name="Café (ml), valeur exacte"])', '77');
    await e.saisir('dialog[open] ::-p-aria([name="Nom de la recette"])', 'Matin doux');
    await e.clic('Enregistrer la recette', 'dialog[open]');
    await e.verifier('la recette est gardée avec son réglage', async () => {
        const [recette, ...autres] = await lues();
        return !autres.length && recette?.params.find((p) => p.id === CAFE)?.value === 77;
    });
    await e.clic('Modifier Matin doux');
    await e.saisir('dialog[open] ::-p-aria([name="Nom de la recette"])', 'Matin fort');
    await e.clic('Enregistrer', 'dialog[open]');
    await e.verifier('la recette est renommée sans doublon', async () => {
        return (await lues()).map((r) => r.name).join() === 'Matin fort';
    });
    await e.photo('recettes');

    const avant = agissent.length;
    await e.clic('Préparer Matin fort');
    await e.confirmer('Préparer');
    await e.verifier('la recette part', () => machine.coule);
    e.ok('elle porte le réglage choisi', agissent[avant]?.includes('01004d'), agissent[avant]);
    await e.clic('Arrêter la préparation');
    await e.confirmer('Arrêter');
    await e.verifier("elle s'arrête", () => !machine.coule);
    await e.clic('Supprimer Matin fort');
    await e.confirmer('Supprimer');
    await e.verifier('la recette est supprimée', async () => (await lues()).length === 0);

    await e.clic('Éteindre');
    await e.confirmer('Éteindre');
    await e.verifier('la machine passe en veille', () => machine.etat === VEILLE);
    await e.voir('En veille');
    await e.clic('Allumer');
    await e.confirmer('Allumer');
    await e.verifier('la machine se rallume', () => machine.etat !== VEILLE, 30_000);
    await e.voir('Prête');

    const hors = { action: 'dispense', beverageId: 1, profileId: 1, params: [{ id: CAFE, value: 5000 }] };
    const refus = await e.api('command', hors);
    e.ok('une quantité hors bornes est refusée', refus.status === 422 || refus.status === 400, refus);
    await e.rienDePlus('elle ne part pas', agissent.length);

    await e.aller('/boissons');
    await e.telephone();
    await e.photo('telephone');
}
