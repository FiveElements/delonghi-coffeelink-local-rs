import { useCallback, useEffect, useState } from 'react';

/** Miroir de `Vue` dans `crates/coffeelink-runtime/src/etat.rs`. */
export interface Vue {
    /** Heure du serveur au moment de l'envoi. */
    maintenant: number;
    /** 0 tant que le port réservé aux machines est fermé. */
    port: number;
    journal: Ligne[];
    machines: VueMachine[];
    /** Faux : le serveur refuse tout ce qui agirait sur une machine. */
    commandes: boolean;
}

export interface VueMachine {
    id: string;
    label: string | null;
    probleme: string | null;
    dsn: string | null;
    ecouteJusqua: number | null;
    sessionDepuis: number | null;
    dernierContact: number | null;
    monitor: Monitor | null;
    file: File;
    /** Change à chaque donnée enregistrée en base : une version, pas une heure. */
    enregistrements: number;
    journal: Ligne[];
}

/** Ce qui est demandé à la machine. */
export interface File {
    encours: Tache | null;
    attente: Tache[];
    /** La plus récente d'abord. */
    finies: Tache[];
    total: number;
}

export interface Tache {
    id: string;
    label: string;
    /** 0 pour un arrêt. */
    rang: number;
    /** La boisson que cette tâche fait couler. */
    preparation?: number;
    /** La machine en a reçu au moins une partie : même annulée, elle a pu agir. */
    partie: boolean;
    etat: 'attente' | 'encours' | 'faite' | 'interrompue' | 'echouee' | 'annulee';
    total: number;
    faits: number;
    motif: string | null;
    creeA: number;
    demarreA: number | null;
    finiA: number | null;
}

export interface Monitor {
    at: number;
    stateByte: number;
    switches: { name: string; label: string }[];
    alarms: { bit: number; name: string | null; ignored: boolean }[];
    pourcent: number | null;
    etapeCle: string | null;
    auRepos: boolean | null;
}

export interface Ligne extends Record<string, unknown> {
    id: number;
    at: number;
    sens: 'entrant' | 'sortant' | 'systeme';
    sujet: string;
    resume: string;
    repetitions: number;
}

/**
 * Ramène toutes les heures du serveur à l'horloge de ce navigateur.
 *
 * Une tablette mal réglée jugerait sinon l'écoute déjà finie, ou un vieil état encore frais.
 */
export function recaler(vue: Vue, ici: number, ecart = ici - vue.maintenant): Vue {
    const local = (t: number | null) => (t === null ? null : t + ecart);
    const tache = (t: Tache) => ({
        ...t,
        creeA: t.creeA + ecart,
        demarreA: local(t.demarreA),
        finiA: local(t.finiA),
    });
    const journal = (lignes: Ligne[]) => lignes.map((l) => ({ ...l, at: l.at + ecart }));
    return {
        ...vue,
        maintenant: vue.maintenant + ecart,
        journal: journal(vue.journal),
        machines: vue.machines.map((m) => ({
            ...m,
            ecouteJusqua: local(m.ecouteJusqua),
            sessionDepuis: local(m.sessionDepuis),
            dernierContact: local(m.dernierContact),
            monitor: m.monitor && { ...m.monitor, at: m.monitor.at + ecart },
            file: {
                ...m.file,
                encours: m.file.encours && tache(m.file.encours),
                attente: m.file.attente.map(tache),
                finies: m.file.finies.map(tache),
            },
            journal: journal(m.journal),
        })),
    };
}

/** L'avance de ce navigateur sur le serveur, apprise du dernier état arrivé. */
let avance: number | undefined;

/** Un état qui arrive à l'instant. */
export function dater(vue: Vue, ici: number): Vue {
    avance = ici - vue.maintenant;
    return recaler(vue, ici);
}

/** L'état livré avec la page : un retour arrière le ressort de l'historique, il garde alors son âge. */
export const daterInitial = (vue: Vue, ici: number): Vue => recaler(vue, ici, avance);

/** Au-delà, le serveur ne répondra plus : une question restée ouverte cacherait le bouton d'arrêt. */
const ATTENTE_MAX = 15_000;
/** Demander la clé interroge plusieurs services de De'Longhi, l'un après l'autre. */
const ATTENTE_CLE = 120_000;

/** Appelle l'API, pour une machine s'il y a lieu ; un refus devient une erreur, avec la phrase du serveur. */
export async function appeler<T>(
    chemin: string,
    machine: string | null,
    { corps, ...options }: Omit<RequestInit, 'body'> & { corps?: unknown } = {},
): Promise<T> {
    let reponse: Response;
    let rendu: unknown;
    try {
        const suite = chemin.includes('?') ? '&' : '?';
        const cible = machine === null ? '' : `${suite}machine=${encodeURIComponent(machine)}`;
        reponse = await fetch(`/api/${chemin}${cible}`, {
            signal: AbortSignal.timeout(chemin === 'lankey' ? ATTENTE_CLE : ATTENTE_MAX),
            ...options,
            ...(corps !== undefined && {
                body: JSON.stringify(corps),
                headers: { 'Content-Type': 'application/json' },
            }),
        });
        rendu = await reponse.json();
    } catch (cause) {
        throw new Error('Le serveur ne répond pas.', { cause });
    }
    // Le serveur est le nôtre : sa réponse est crue sur parole, ici et dans `suivre` seulement.
    /* oxlint-disable typescript/no-unsafe-type-assertion */
    if (!reponse.ok) {
        // `message` : les refus du framework, avant d'atteindre nos routes.
        const refus = rendu as { error?: string; message?: string } | null;
        throw new Error(refus?.error || refus?.message || `Le serveur a refusé (${reponse.status}).`);
    }
    return rendu as T;
    /* oxlint-enable typescript/no-unsafe-type-assertion */
}

/** La phrase à montrer pour ce qui a été levé : n'importe quoi peut l'être. */
export const raison = (e: unknown): string => (e instanceof Error ? e.message : String(e));

export function nomMachine(m: VueMachine): string {
    return m.label || (m.id === 'm1' ? 'Machine' : `Machine ${m.id}`);
}

/** Tous les journaux en un seul, du plus récent au plus ancien ; `qui` dit d'où vient la ligne. */
export function journalCommun(vue: Vue): (Ligne & { qui: string })[] {
    const deMachines = vue.machines.flatMap((m) => m.journal.map((l) => ({ ...l, qui: nomMachine(m) })));
    const duPort = vue.journal.map((l) => ({ ...l, qui: 'Serveur' }));
    return [...deMachines, ...duPort].toSorted((a, b) => b.at - a.at || b.id - a.id);
}

const REPRISE_MIN = 1_000;
const REPRISE_MAX = 30_000;
/** Le serveur envoie l'état dès la connexion : passé ce délai, ce qui est affiché n'est pas confirmé. */
const SILENCE_MAX = 3_000;

/**
 * Suit le flux d'état ; rend de quoi l'arrêter.
 *
 * Le navigateur reprend seul après une coupure, mais abandonne pour de bon si le serveur a refusé
 * la connexion : c'est à nous de rouvrir. Un onglet masqué rend sa place, comptée des deux côtés.
 */
export function suivre(recevoir: (vue: Vue) => void, brancher: (branche: boolean) => void): () => void {
    let flux: EventSource | null = null;
    let reprise: ReturnType<typeof setTimeout> | undefined;
    let silence: ReturnType<typeof setTimeout> | undefined;
    let delai = REPRISE_MIN;

    function fermer() {
        clearTimeout(reprise);
        clearTimeout(silence);
        flux?.close();
        flux = null;
    }
    function ouvrir() {
        fermer();
        const source = new EventSource('/api/events');
        flux = source;
        silence = setTimeout(() => brancher(false), SILENCE_MAX);
        source.addEventListener('etat', (e: MessageEvent<string>) => {
            clearTimeout(silence);
            // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- voir `appeler`
            recevoir(JSON.parse(e.data) as Vue);
            brancher(true);
        });
        source.addEventListener('open', () => (delai = REPRISE_MIN));
        source.addEventListener('error', () => {
            brancher(false);
            if (source.readyState !== EventSource.CLOSED) return;
            clearTimeout(reprise);
            reprise = setTimeout(ouvrir, delai);
            delai = Math.min(delai * 2, REPRISE_MAX);
        });
    }
    function selonVisibilite() {
        if (document.hidden) fermer();
        else if (!flux) ouvrir();
    }

    document.addEventListener('visibilitychange', selonVisibilite);
    selonVisibilite();
    return () => {
        document.removeEventListener('visibilitychange', selonVisibilite);
        fermer();
    };
}

/** L'état poussé par le serveur, et si le flux est branché : un écran figé doit se dire figé. */
export function useEtat(initial: Vue): { vue: Vue; branche: boolean; recevoir: (vue: Vue) => void } {
    const [vue, setVue] = useState(() => daterInitial(initial, Date.now()));
    const [branche, setBranche] = useState(true);
    const recevoir = useCallback((v: Vue) => setVue(dater(v, Date.now())), []);
    useEffect(() => suivre(recevoir, setBranche), [recevoir]);
    return { vue, branche, recevoir };
}

/** L'heure courante, rafraîchie chaque seconde : un état vieillit même quand rien n'arrive. */
export function useMaintenant(): number {
    const [maintenant, setMaintenant] = useState(() => Date.now());
    useEffect(() => {
        const minuteur = setInterval(() => setMaintenant(Date.now()), 1000);
        return () => clearInterval(minuteur);
    }, []);
    return maintenant;
}

/** Au-delà, un état lu n'est plus présenté comme actuel (ms). */
export const AGE_PERIME = 90_000;
/** Une progression se périme bien plus vite : une barre figée affirmerait une préparation en cours. */
export const AGE_PROGRESSION = 20_000;

export function libelleEtat(octet: number): string {
    if (octet === 0x04) return 'En veille';
    if (octet === 0x00) return 'En chauffe';
    if (octet === 0x02) return 'Prête';
    return `Allumée (état 0x${octet.toString(16).padStart(2, '0')})`;
}

const ETAPES: Record<string, string> = {
    chauffe: 'Chauffe',
    mouture: 'Mouture',
    infusion: 'Infusion',
    cafe: 'Écoulement du café',
    lait: 'Écoulement du lait',
    eauChaude: "Écoulement de l'eau chaude",
    fini: 'Terminée',
};

export function libelleEtape(cle: string | null): string {
    return (cle && ETAPES[cle]) || 'Préparation en cours';
}

const ALARMES: Record<string, string> = {
    EMPTY_WATER_TANK: "Réservoir d'eau vide",
    COFFEE_WASTE_CONTAINER_FULL: 'Bac à marc plein',
    DESCALE_ALARM: 'Détartrage nécessaire',
    REPLACE_WATER_FILTER: 'Filtre à eau à remplacer',
    COFFE_GROUND_TOO_FINE: 'Mouture trop fine',
    COFFEE_BEANS_EMPTY: 'Bac à grains vide',
    MACHINE_TO_SERVICE: 'Entretien nécessaire',
    TOO_MUCH_COFFEE: 'Trop de café',
    COFFEE_INFUSER_MOTOR_NOT_WORKING: "Moteur de l'infuseur en panne",
    EMPTY_DRIP_TRAY: 'Bac d’égouttage à vider',
    HYDRAULIC_CIRCUIT_PROBLEM: 'Problème du circuit hydraulique',
    CLEAN_KNOB: 'Molette sur nettoyage',
    COFFEE_BEANS_EMPTY_TWO: 'Second bac à grains vide',
    BEAN_HOPPER_ABSENT: 'Bac à grains absent',
    GRID_PRESENCE: 'Grille à vérifier',
    INFUSER_SENSE: 'Infuseur à vérifier',
    EXPANSION_SUBMODULES_PROB: "Problème d'un module d'extension",
    CONDENSE_FAN_PROBLEM: 'Problème du ventilateur',
};

/** Un bit que l'app officielle ignore est montré comme tel, jamais nommé au hasard. */
export function libelleAlarme(a: Monitor['alarms'][number]): string {
    return a.name ? (ALARMES[a.name] ?? a.name) : `Bit ${a.bit}, ignoré par l'application officielle`;
}
