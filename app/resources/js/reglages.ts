import type { VueMachine } from './etat';

/** Une option : un bit d'un octet que plusieurs options partagent. */
export interface Option {
    cle: string;
    label: string;
    /** `null` tant que la machine ne l'a pas donnée : une option non lue n'est pas une option éteinte. */
    value: boolean | null;
    supporte: boolean;
}

export interface Reglage {
    addr: number;
    cle: string;
    label: string;
    value: number | null;
    at: number | null;
    source: string | null;
    min: number;
    max: number;
    supporte: boolean;
    bits?: Option[];
    /** Les options ont été lues il y a peu : on peut en changer une sans défaire les autres. */
    fresh?: boolean;
}

/** Réponse de `GET /api/settings`. */
export interface Reglages {
    reglages: Reglage[];
    model: string | null;
    modelName: string | null;
}

/** Miroir de `SOURCE_ECRITE` dans `app/src/reglages.rs`. */
const ECRIT = 'écrit (non relu)';

const ECHELLES: Record<string, { depart: number; noms: string[] }> = {
    waterHardness: { depart: 1, noms: ['douce', 'moyenne', 'dure', 'très dure'] },
    temperature: { depart: 0, noms: ['basse', 'moyenne', 'haute', 'maximale'] },
};

/** La valeur, avec son sens quand l'échelle en a un. */
export function enClair({ cle }: Pick<Reglage, 'cle'>, valeur: number): string {
    const echelle = ECHELLES[cle];
    const nom = echelle?.noms[valeur - echelle.depart];
    return nom ? `${valeur} (${nom})` : String(valeur);
}

export const nonRelu = (r: Reglage) => r.source === ECRIT;

export function origine(r: Reglage): string {
    if (r.value === null) return 'Jamais lu sur la machine.';
    if (nonRelu(r)) return 'Valeur envoyée, pas encore relue sur la machine.';
    return 'Valeur lue sur la machine.';
}

/** Ce qui se propose, et ce que ce modèle ne déclare pas. */
export function trier(reglages: Reglage[]): { proposes: Reglage[]; absents: string[] } {
    return {
        proposes: reglages
            .map((r) => (r.bits ? { ...r, bits: r.bits.filter((b) => b.supporte) } : r))
            .filter((r) => (r.bits ? r.bits.length > 0 : r.supporte)),
        absents: reglages.flatMap((r) =>
            r.bits ? r.bits.filter((b) => !b.supporte).map((b) => b.label) : r.supporte ? [] : [r.label],
        ),
    };
}

/** Un réglage est en file ou en cours : le serveur en refuserait un autre. */
export function reglagesEnCours({ file }: VueMachine): boolean {
    return [file.encours, ...file.attente].some((t) => t?.label.startsWith('Réglage'));
}

/** Une écriture dont on attend la relecture. */
export interface Envoi {
    addr: number;
    value: number;
}

/** La machine n'accuse rien : seule la relecture dit si elle a gardé la valeur. */
export function ecart(envoi: Envoi | undefined, r: Reglage): string | null {
    if (!envoi || nonRelu(r) || r.value === null || r.value === envoi.value) return null;
    return r.bits
        ? "La machine n'a pas gardé les options envoyées : les valeurs montrées sont les siennes."
        : `La machine a répondu ${enClair(r, r.value)} après l'envoi de ${enClair(r, envoi.value)}.`;
}
