import { useCallback, useEffect, useState } from 'react';

import { appeler, raison, type File, type Tache } from '../etat';

export interface Reglages {
    grinder: number;
    temperature: number;
    aroma: number;
}

/** Un profil lu sur la machine, et le visuel que ce serveur lui associe. */
export interface Grain extends Reglages {
    index: number;
    name: string | null;
    at: number;
    /** Faux : supprimé de la machine. */
    visible: boolean | null;
    /** L'index 0 n'est pas un café, mais l'interrupteur de la fonction. */
    isToggle: boolean;
    roast: number | null;
    /** Date de la photo ; sert aussi de version dans son adresse. */
    imageAt: number | null;
}

/** Une configuration mémorisée par ce serveur : la machine n'en sait rien. */
export interface Fiche extends Reglages {
    id: string;
    name: string;
    roast: number | null;
    at: number;
    imageAt: number | null;
}

export interface Borne {
    min: number;
    max: number;
    /** Faux : plage de prudence, que la machine ne confirme pas. */
    verified: boolean;
}

/** Ce que la machine a mesuré ; `null` partout tant que rien n'a été lu. */
export interface Mesure {
    ecoulementS: number | null;
    espressos: number | null;
    seuil: number;
    permis: boolean | null;
}

/** Réponse de `GET /api/beanadapt`. */
export interface Tableau {
    beans: Grain[];
    activeBean: { index: number; disagree: boolean } | null;
    presets: Fiche[];
    bounds: Record<keyof Reglages, Borne>;
    sync: Mesure;
}

/** Ce qu'on édite. Sans `image`, la photo enregistrée ne change pas ; `null` la retire. */
export interface Brouillon extends Reglages {
    name: string;
    roast: number | null;
    image?: string | null;
}

/** Ce que la machine retient d'un nom. */
export const NOM_MAX = 20;

export const LIBELLES: Record<keyof Reglages, string> = {
    grinder: 'Mouture',
    temperature: 'Température',
    aroma: 'Arôme',
};
export const REGLAGES = ['grinder', 'temperature', 'aroma'] as const satisfies (keyof Reglages)[];

export const TORREFACTIONS = ['Claire', 'Moyenne', 'Foncée', 'Très foncée'];

export const nomGrain = (nom: string | null) => nom || 'Sans nom';

export const decrire = (r: Reglages) => `mouture ${r.grinder}, température ${r.temperature}, arôme ${r.aroma}`;

export const brouillonDe = ({ name, grinder, temperature, aroma, roast }: Grain | Fiche): Brouillon => ({
    name: name ?? '',
    grinder,
    temperature,
    aroma,
    roast,
});

/** La photo envoyée est enregistrée : seule une autre, choisie entre-temps, reste à envoyer. */
export const sansPhoto = (brouillon: Brouillon, envoyee: Brouillon['image']): Brouillon =>
    brouillon.image === envoyee ? { ...brouillon, image: undefined } : brouillon;

/** Vrai si enregistrer ce brouillon changerait la fiche. */
export function differe(brouillon: Brouillon, fiche: Fiche): boolean {
    const connu = brouillonDe(fiche);
    const cles = ['name', 'roast', ...REGLAGES] as const;
    return brouillon.image !== undefined || cles.some((cle) => brouillon[cle] !== connu[cle]);
}

/** Une image échappe à `appeler` : sans la machine, elle viendrait de celle par défaut. */
export function adressePhoto(machine: string, objet: Grain | Fiche): string | null {
    if (objet.imageAt === null) return null;
    const [route, cible] =
        'id' in objet
            ? ['beanpresets', `id=${encodeURIComponent(objet.id)}`]
            : ['beans/visual', `index=${objet.index}`];
    return `/api/${route}/image?${cible}&v=${objet.imageAt}&machine=${encodeURIComponent(machine)}`;
}

/** Les libellés de `crates/coffeelink-runtime/src/grains.rs`. D'autres tâches parlent aussi d'un profil. */
const DE_GRAINS = /^(Balayage des grains |(Lecture|Choix|Écriture|Suppression|Vérification) du profil \d+$)/;
const estDeGrains = (t: Tache) => DE_GRAINS.test(t.label);

/** Ce que la machine fait pour cette page, et son dernier échec s'il n'a pas été suivi d'un succès. */
export function suivreFile(file: File): { enCours: Tache | null; echec: Tache | null } {
    const enCours = [file.encours, ...file.attente].find((t) => t && estDeGrains(t)) ?? null;
    const derniere = file.finies.find(estDeGrains);
    return { enCours, echec: !enCours && derniere?.etat === 'echouee' ? derniere : null };
}

/** Le tableau des grains, relu chaque fois que `version` change ou qu'on le demande. */
export function useGrains(machine: string, version: number) {
    const [tableau, setTableau] = useState<Tableau | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);
    const [demande, setDemande] = useState(0);
    useEffect(() => {
        const abandon = new AbortController();
        appeler<Tableau>('beanadapt', machine, { signal: abandon.signal }).then(
            (t) => {
                if (abandon.signal.aborted) return;
                setTableau(t);
                setErreur(null);
            },
            (e: unknown) => {
                if (!abandon.signal.aborted) setErreur(raison(e));
            },
        );
        return () => abandon.abort();
    }, [machine, version, demande]);
    const relire = useCallback(() => setDemande((n) => n + 1), []);
    return { tableau, erreur, relire };
}

/** Le format commun des visuels, celui de la version Node.js. */
export const PHOTO = { largeur: 300, hauteur: 340 };

export interface Cadrage {
    /** 1 : la plus grande zone possible. */
    zoom: number;
    /** De 0 (gauche, haut) à 1 (droite, bas). */
    x: number;
    y: number;
}

/** La zone de la photo d'origine à garder, au rapport du format commun. */
export function zone(largeur: number, hauteur: number, { zoom, x, y }: Cadrage) {
    const echelle = Math.min(largeur / PHOTO.largeur, hauteur / PHOTO.hauteur) / zoom;
    const [l, h] = [PHOTO.largeur * echelle, PHOTO.hauteur * echelle];
    return { x: (largeur - l) * x, y: (hauteur - h) * y, largeur: l, hauteur: h };
}
