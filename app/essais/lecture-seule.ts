import type { Essai } from './banc.ts';

/** `COFFEELINK_COMMANDES=false` : lire reste possible, rien d'autre ne part. */
export async function lectureSeule(e: Essai): Promise<void> {
    await e.aller('/boissons');
    await e.voir('Lecture seule');
    e.ok('préparer est désactivé', await e.inactif('Préparer Espresso'));
    await e.aller('/grains');
    await e.clic('Lire les profils');
    await e.voir('Brésil', 40_000);
    e.ok('activer est désactivé', await e.inactif('Activer'));
    for (const commande of [{ action: 'on' }, { action: 'selectBean', beanId: 2 }]) {
        const { status } = await e.api('command', commande);
        e.ok(`l'API refuse ${commande.action}`, status === 409 || status === 403, status);
    }
    await e.rienDePlus('la machine ne reçoit aucune commande', 0);
}
