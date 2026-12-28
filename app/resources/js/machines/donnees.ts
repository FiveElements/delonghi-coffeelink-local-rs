import type { Vue } from '../etat';

/** Une entrée de `GET /api/machines`. La clé LAN n'y figure jamais, seulement son numéro. */
export interface Resume {
    id: string;
    /** Le nom choisi, sinon celui du modèle, sinon l'identifiant. */
    label: string;
    custom: string | null;
    ip: string | null;
    ipSource: string;
    /** Une adresse est enregistrée, et peut donc être oubliée. */
    ipCachedAt: number | null;
    dsn: string | null;
    dsnSource: string;
    lanKeySet: boolean;
    lanKeyId: number | null;
    lanKeySource: string;
    lanKeyCachedAt: number | null;
    model: {
        key: string | null;
        machineName: string | null;
        matchesCatalog: boolean | null;
        catalogType: string;
        catalogBeverages: number;
    };
    reading: { label: string; remaining: number } | null;
    importedAt: number | null;
    counts: { props: number; stats: number; beanSystems: number; recipes: number };
    envForced: { ip: boolean; lanKey: boolean; dsn: boolean };
    /** L'adresse et la clé sont là. */
    ready: boolean;
    duplicates: { id: string; label: string; reason: 'dsn' | 'address' }[];
}

export interface Parc {
    defaultId: string;
    machines: Resume[];
    server: { ip: string | null; port: number; problem: string | null };
}

/** Ce qu'a répondu l'adresse saisie. */
export interface Sonde {
    reachable: boolean;
    isMachine: boolean;
    status: number | null;
    error: string | null;
}

export interface ReponseAdresse {
    ip: string | null;
    dsn: string | null;
    probe: Sonde;
    initialRead: string[] | null;
}

export interface ReponseCle {
    keyId: number;
    changed: boolean;
    initialRead: string[] | null;
    cloudSession: boolean;
}

export type ReponseRetrait =
    | { removed: true; reset?: undefined }
    | { reset: true; cleared: { props: number; stats: number }; envRestored: string[] };

/** Un compte rendu : ce qui a été fait, et si cela suffit. */
export interface Rapport {
    status: 'success' | 'warning' | 'error';
    title: string;
    description?: string;
}

const pluriel = (n: number, mot: string) => `${n.toLocaleString('fr-FR')} ${mot}${n > 1 ? 's' : ''}`;

export function compter({ props, stats, beanSystems, recipes }: Resume['counts']): string {
    return [
        pluriel(props, 'propriété'),
        pluriel(stats, 'compteur'),
        `${beanSystems} profil${beanSystems > 1 ? 's' : ''} de grains`,
        pluriel(recipes, 'recette'),
    ].join(', ');
}

const lectureLancee = (noms: string[] | null) =>
    noms?.length ? `Lecture du modèle et des noms lancée (${pluriel(noms.length, 'propriété')}).` : undefined;

/** Trois verdicts : c'est elle, c'est autre chose, ou personne ne répond. L'adresse est gardée. */
export function direSonde(quoi: string, sonde: Sonde, dsn: string | null, lue: string[] | null = null): Rapport {
    if (sonde.isMachine) {
        const numero = dsn ? `Numéro de série : ${dsn}.` : '';
        return {
            status: 'success',
            title: `${quoi}, et la machine répond`,
            description: [numero, lectureLancee(lue)].filter(Boolean).join(' '),
        };
    }
    if (sonde.reachable) {
        return {
            status: 'warning',
            title: `${quoi}, mais ce n'est pas une machine à café`,
            description: `Quelque chose y répond (HTTP ${sonde.status ?? '?'}) sans donner de numéro de série.`,
        };
    }
    return {
        status: 'warning',
        title: `${quoi}, mais personne n'y répond`,
        description: `${sonde.error ?? 'Sans détail'}. Vérifier l'adresse, et que la machine est sous tension.`,
    };
}

export function direCle({ keyId, changed, initialRead, cloudSession }: ReponseCle, memoriser: boolean): Rapport {
    const session = cloudSession
        ? 'Session du compte mémorisée.'
        : "La session du compte n'a pas pu être mémorisée : le mot de passe sera redemandé.";
    return {
        status: 'success',
        title: `Clé ${changed ? 'enregistrée' : 'confirmée'} (numéro ${keyId})`,
        description: [lectureLancee(initialRead), memoriser ? session : ''].filter(Boolean).join(' ') || undefined,
    };
}

const IMPOSES: Record<string, string> = { ip: 'MACHINE_IP', lanKey: 'LANIP_KEY', dsn: 'MACHINE_DSN' };

export function direRetrait(nom: string, r: ReponseRetrait): Rapport {
    if (!r.reset) return { status: 'success', title: `${nom} supprimée, avec toutes ses données` };
    const reste = r.envRestored.map((v) => IMPOSES[v] ?? v).join(', ');
    return {
        status: reste ? 'warning' : 'success',
        title: `${nom} remise à zéro`,
        description: reste ? `L'environnement du serveur impose encore ${reste}.` : undefined,
    };
}

/** Change dès que la liste est à relire : ajout, retrait, nom, lecture enregistrée ou qui avance. */
export function versionParc(vue: Vue): string {
    const de = (m: Vue['machines'][number]) =>
        [m.id, m.label, m.dsn, m.probleme, m.enregistrements, m.file.encours?.id, m.file.encours?.faits].join(':');
    return vue.machines.map(de).join('|');
}
