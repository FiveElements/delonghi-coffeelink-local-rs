import { useCallback, useEffect, useState } from 'react';

import { AGE_PROGRESSION, appeler, raison, type Monitor, type Tache, type VueMachine } from './etat';
import images from './images-boissons.json';

/** Un paramètre de recette ; les bornes viennent d'une lecture, la valeur de l'autre. */
interface Parametre {
    id: number;
    label: string;
    unit: string;
    /** Pour grouper l'affichage, jamais pour masquer. */
    kind: 'user' | 'advanced' | 'maint';
    min?: number;
    def?: number;
    max?: number;
    value?: number;
}

export interface Borne extends Parametre {
    min: number;
    def: number;
    max: number;
}

interface Lecture {
    at: number;
    /** Faux : la trame s'est mal découpée, ses valeurs sont douteuses. */
    exact: boolean;
    params: Parametre[];
}

export interface Boisson {
    id: number;
    label: string;
    slug: string;
    category: string;
    ingredients: number[];
    /** Aucune propriété connue ne la décrit. */
    unaddressable: boolean;
    /** La machine laisse choisir ses ingrédients. */
    composable: boolean;
    /** Index du dessin choisi sur la machine, pour une recette de la machine. */
    icon: number | null;
    bounds: Lecture | null;
    values: Lecture | null;
    beanSystem: { index: number; name: string | null } | null;
}

/** Réponse de `GET /api/beverages`. */
export interface Catalogue {
    model: { type: string; nProfiles: number; fallback: boolean };
    categories: Record<string, string>;
    beverages: Boisson[];
    order: number[] | null;
}

/** Réponse de `GET /api/profiles`. */
export interface Profils {
    profiles: { id: number; name: string | null; renamed: boolean }[];
    active: { id: number } | null;
}

export interface Reglage {
    id: number;
    value: number;
}

export interface Recette {
    recipe: {
        id: string;
        name: string;
        beverageId: number;
        profileId: number;
        params: Reglage[];
        icon: number | null;
        apercu: { label: string } | null;
        /** Renvoyé avec une demande : le serveur refuse si la recette a changé depuis. */
        updatedAt: number;
    };
    /** `null` si ce modèle ne connaît pas cette boisson. */
    beverage: Boisson | null;
}

/** Réponse de `/api/recipes`. */
export interface Recettes {
    recipes: Recette[];
}

/** Une quantité et les réglages qui n'ont de sens qu'avec elle. */
export const INGREDIENTS = [
    { quantite: 1, options: [2, 4], nom: 'Café' },
    { quantite: 9, options: [12, 28], nom: 'Lait' },
    { quantite: 15, options: [], nom: 'Eau chaude' },
] as const satisfies { quantite: number; options: number[]; nom: string }[];

/** Ce qui se règle : seulement ce dont la machine a donné les bornes, sans ambiguïté. */
export function bornes(b: Boisson): Borne[] {
    if (!b.bounds?.exact) return [];
    const lues = b.bounds.params;
    return b.ingredients.flatMap((id) => {
        const p = lues.find((l) => l.id === id);
        if (p?.min === undefined || p.def === undefined || p.max === undefined) return [];
        return [{ ...p, min: p.min, def: p.def, max: p.max }];
    });
}

const dans = (b: Borne, v: number | undefined): v is number => v !== undefined && v >= b.min && v <= b.max;

/** La machine met 0 ou 255 dans un réglage jamais configuré : hors bornes, ce n'est pas une valeur. */
const valeurProfil = (b: Boisson, p: Borne) => {
    const v = b.values?.exact ? b.values.params.find((l) => l.id === p.id)?.value : undefined;
    return dans(p, v) ? v : undefined;
};

export const valeurUsine = (p: Borne) => (dans(p, p.def) ? p.def : undefined);

/** Point de départ d'un réglage : le profil, sinon l'usine, sinon le minimum. */
export const valeurDepart = (b: Boisson, p: Borne) => valeurProfil(b, p) ?? valeurUsine(p) ?? p.min;

/**
 * Ce qui part quand on prépare sans rien régler, et d'où cela vient.
 *
 * Un réglage que ni le profil ni l'usine ne donnent est omis : la machine applique alors le sien.
 */
export function reglagesDirects(b: Boisson): { reglages: Reglage[]; source: string } {
    const reglages: Reglage[] = [];
    let duProfil = 0;
    for (const p of bornes(b)) {
        const profil = valeurProfil(b, p);
        const value = profil ?? valeurUsine(p);
        if (value === undefined) continue;
        reglages.push({ id: p.id, value });
        if (profil !== undefined) duProfil++;
    }
    if (!reglages.length) return { reglages, source: 'Réglages laissés à la machine.' };
    if (duProfil === reglages.length) return { reglages, source: 'Réglages du profil.' };
    if (!duProfil) return { reglages, source: "Réglages d'usine : ceux du profil n'ont pas été lus." };
    return { reglages, source: "Réglages du profil, complétés par ceux d'usine." };
}

const EMPLACEMENT = /^cstm_recipe_/;

/** La valeur qui dit « pas de cet ingrédient », ou rien si ce réglage garde la sienne. */
export function valeurAbsente(b: Boisson, id: number): number | undefined {
    if (INGREDIENTS.some((i) => i.quantite === id)) return 0;
    const option = INGREDIENTS.some((i) => (i.options as readonly number[]).includes(id));
    return option && EMPLACEMENT.test(b.slug) ? 255 : undefined;
}

export const estAbsent = (reglages: Reglage[], quantite: number) =>
    !reglages.some((r) => r.id === quantite && r.value > 0);

/** Les réglages en clair. Les techniques partent aussi, ils sont comptés. */
export function resumer(b: Boisson, reglages: Reglage[]): string {
    const connus = new Map([...(b.values?.params ?? []), ...(b.bounds?.params ?? [])].map((p) => [p.id, p]));
    const morceaux: string[] = [];
    let techniques = 0;
    for (const { id, value } of reglages) {
        const p = connus.get(id);
        if (!p || p.kind !== 'user' || value === 255) techniques++;
        else if (value === 0 && valeurAbsente(b, id) === 0) morceaux.push(`sans ${p.label.toLowerCase()}`);
        else if (p.min === 0 && p.max === 1) morceaux.push(`${p.label} : ${value ? 'oui' : 'non'}`);
        else morceaux.push(`${p.label} ${value}${p.unit === 'ml' ? ' ml' : ''}`);
    }
    if (techniques) morceaux.push(techniques > 1 ? `${techniques} réglages techniques` : '1 réglage technique');
    return morceaux.join(' · ');
}

/** La contenance, pour reconnaître une boisson d'un coup d'œil. */
export function contenance(b: Boisson): string {
    const quantites = reglagesDirects(b).reglages.filter((r) => INGREDIENTS.some((i) => i.quantite === r.id));
    return resumer(b, quantites);
}

/** Le dessin d'une boisson : celui choisi sur la machine, sinon celui de l'application officielle. */
export function dessin(id: number, icone: number | null): string | null {
    const fichier = icone === null ? (images.parId as Record<string, string>)[id] : images.choixRecettePerso[icone];
    return fichier ? `${images.chemin}/${fichier}.webp` : null;
}

export interface Rayon {
    titre: string;
    boissons: Boisson[];
}

/** L'ordre de l'écran de la machine s'il est connu, sinon par catégorie. */
export function rayons({ beverages, categories, order }: Catalogue): Rayon[] {
    const tous: Rayon[] = order?.length
        ? [
              {
                  titre: 'Comme sur la machine',
                  boissons: order.flatMap((id) => beverages.find((b) => b.id === id) ?? []),
              },
              { titre: 'Autres boissons', boissons: beverages.filter((b) => !order.includes(b.id)) },
          ]
        : Object.entries(categories).map(([cle, titre]) => ({
              titre,
              boissons: beverages.filter((b) => b.category === cle),
          }));
    return tous.filter((r) => r.boissons.length);
}

/** Les profils à proposer : ceux que quelqu'un a nommés, sinon tous. */
export function profilsProposes({ profiles }: Profils): { id: number; nom: string }[] {
    const nommes = profiles.filter((p) => p.renamed);
    return (nommes.length ? nommes : profiles).map((p) => ({ id: p.id, nom: p.name ?? `Profil ${p.id}` }));
}

/** Une boisson qui coule encore a été demandée depuis moins longtemps que cela (ms). */
const DUREE_MAX = 10 * 60_000;

export interface Suivi {
    /** Une préparation est demandée ou coule : rien d'autre ne doit être lancé. */
    enCours: boolean;
    /** La boisson, quand c'est ce serveur qui l'a demandée ; la dernière demandée si rien ne coule. */
    boisson: number | null;
    /** La progression que rapporte la machine, si elle est récente. */
    progression: Monitor | null;
    arretDemande: boolean;
    /** Le dernier arrêt n'a pas été confirmé : la machine coule peut-être encore. */
    arretManque: Tache | null;
    /** Il y a, ou il peut y avoir, quelque chose à arrêter. */
    arretUtile: boolean;
    /** La dernière préparation n'a pas abouti. */
    manquee: Tache | null;
    /** Allumer, éteindre ou choisir un profil n'a pas pu partir : la machine est restée injoignable. */
    nonPartie: Tache | null;
    /** La tâche dont la boisson coule. À rendre au prochain appel, pour savoir qu'elle a fini. */
    coule: string | null;
}

export function suivre({ monitor, file }: VueMachine, maintenant: number, coulait: string | null): Suivi {
    const vives = [file.encours, ...file.attente].filter((t) => t !== null);
    // Le serveur garde sa tâche ouverte plus longtemps que la boisson ne coule. Un arrêt la coupe, et la
    // machine qui revient au repos après avoir coulé a fini ; au repos avant, elle n'a pas commencé.
    const demandee = vives.find(
        (t) => t.preparation !== undefined && t.faits < t.total && !(t.id === coulait && monitor?.auRepos === true),
    );
    const progression = monitor?.auRepos === false && maintenant - monitor.at < AGE_PROGRESSION ? monitor : null;
    const derniere = file.finies.find((t) => t.preparation !== undefined);
    const finie = (t: Tache) => t.finiA ?? 0;
    const recente = derniere && maintenant - finie(derniere) < DUREE_MAX ? derniere : undefined;
    const coule = !!progression && !!demandee?.demarreA && progression.at >= demandee.demarreA;
    const enCours = !!demandee || !!progression;
    const ratee = (t: Tache) => t.etat === 'echouee' || t.etat === 'annulee';

    const arretDemande = vives.some((t) => t.rang === 0);
    const arret = file.finies.find((t) => t.rang === 0 && maintenant - finie(t) < DUREE_MAX);
    // Vue au repos depuis, ou relancée depuis : l'alerte n'a plus d'objet.
    const depasse = (t: Tache) =>
        (monitor?.auRepos === true && monitor.at >= finie(t)) || ((demandee ?? derniere)?.creeA ?? 0) > finie(t);
    const arretManque = !arretDemande && arret && ratee(arret) && !depasse(arret) ? arret : null;

    // Partie puis perdue de vue, une boisson peut couler encore, sauf si un arrêt a été confirmé depuis.
    const arretee = (t: Tache) => t.etat === 'echouee' && arret?.etat === 'faite' && finie(arret) >= finie(t);
    const manquee = !demandee && recente && ratee(recente) && !arretee(recente) ? recente : null;
    // La dernière demande seulement : une plus récente a pu partir depuis.
    const geste = file.finies.find((t) => t.rang === 1);
    const nonPartie =
        geste && jamaisPartie(geste) && geste.preparation === undefined && maintenant - finie(geste) < DUREE_MAX
            ? geste
            : null;
    return {
        enCours,
        boisson: demandee?.preparation ?? recente?.preparation ?? null,
        progression,
        arretDemande,
        arretManque,
        arretUtile: enCours || arretDemande || !!arretManque || manquee?.etat === 'echouee',
        manquee,
        nonPartie: vives.some((t) => t.rang === 1) ? null : nonPartie,
        coule: coule ? demandee.id : coulait,
    };
}

/** Le serveur l'a gardée sans que la machine vienne la prendre : elle n'a rien pu faire. */
export const jamaisPartie = ({ etat, motif, partie }: Tache) => !partie && etat === 'annulee' && motif === 'muette';

/** Le motif d'un échec, en fin de phrase ; « muette » est un code, que les phrases disent déjà. */
export const direMotif = ({ motif }: Tache) =>
    motif && motif !== 'muette' ? ` Motif : ${motif.replace(/\.$/, '')}.` : '';

/** Le temps de laisser arriver les propriétés suivantes : la machine les envoie une à une. */
const REGROUPEMENT = 400;

/** Une donnée de l'API, relue chaque fois que `version` change. L'ancienne reste montrée entre-temps. */
export function useLecture<T>(chemin: string, machine: string, version: number | string) {
    const [lue, setLue] = useState<{ chemin: string; donnees: T } | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);
    const [demande, setDemande] = useState(0);
    const jamais = lue?.chemin !== chemin;
    useEffect(() => {
        const abandon = new AbortController();
        const lire = async () => {
            try {
                const donnees = await appeler<T>(chemin, machine, { signal: abandon.signal });
                if (abandon.signal.aborted) return;
                setLue({ chemin, donnees });
                setErreur(null);
            } catch (e) {
                if (!abandon.signal.aborted) setErreur(raison(e));
            }
        };
        const minuteur = setTimeout(() => void lire(), jamais ? 0 : REGROUPEMENT);
        return () => {
            clearTimeout(minuteur);
            abandon.abort();
        };
    }, [chemin, machine, version, demande, jamais]);
    const relire = useCallback(() => setDemande((n) => n + 1), []);
    // Les réglages d'un autre profil ne doivent jamais passer pour ceux du profil choisi.
    const recevoir = (donnees: T) => setLue({ chemin, donnees });
    return { donnees: jamais ? null : lue.donnees, erreur, recevoir, relire };
}
