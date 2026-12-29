import type { Ligne, Monitor } from '../etat';

type Champs = Record<string, unknown>;

export interface Sommes {
    at: number;
    profiles: Record<string, number>;
    customRecipes: number;
    names: number;
}

interface RequeteOta {
    at: number;
    method: string;
    url: string;
    from: string;
}

/** Réponse de `GET /api/system`, pour ce que l'écran en montre. */
export interface Systeme {
    deviceSheet: {
        capturedAt: string;
        hardware: Champs;
        firmware: { sw_version: string; agent: string; sdk: string; builtAt: string; module_updated_at: string };
        findings: { level: 'warn' | 'info'; title: string; detail: string }[];
    };
    model: {
        type: string;
        key: string;
        nProfiles: number;
        nBeverages: number;
        fallback: boolean;
        detectedKey: string | null;
    };
    identification: {
        key: string | null;
        source: string;
        machineName: string | null;
        serial: string | null;
        at: number | null;
        matchesCatalog: boolean | null;
        detected: { type?: string } | null;
        knownModels: number;
        tableVersion: string | number;
    };
    network: {
        machineIp: string | null;
        serverIp: string | null;
        serverPort: number;
        generation: string;
        dsn: string | null;
        dsnSource: string;
    };
    local: { reachable: boolean; status?: number; error?: string; regtoken?: Champs };
    protocol: {
        lanKeyId: number | null;
        lanKeySet: boolean;
        lanKeySource: string;
        sessionActive: boolean;
        lastRegisterAt: number;
        sendProperty: string;
        crypto: string;
        activeProfile: number;
        activeProfileConfirmed: boolean;
    };
    ota: {
        lanRequests: RequeteOta[];
        lanNote: string;
        cloud: { last: { at: number; status: number; updateAvailable: boolean; version?: unknown } | null };
    };
    storage: {
        file: string;
        schemaVersion: number;
        journalMode: string;
        synchronous: number;
        sqliteVersion: string;
        sizeBytes: number;
        counts: { props: number; stats: number; beanSystems: number; recipes: number; beanImages: number };
    };
    machineState: {
        lastMonitor: Monitor | null;
        lastDataResponse: { at: number; hex: string } | null;
        checksums: Sommes | null;
        propsRead: number;
        importedAt: number | null;
    };
}

/** Réponse de `GET /api/checksums`. `null` : on ne sait pas, ce qui n'est pas « à jour ». */
export interface EtatSommes {
    checksums: Sommes | null;
    previous: Sommes | null;
    changed: string[];
}

/** Le serveur lui-même. `commit` manque à une compilation locale. */
export interface Serveur {
    version: string;
    commit: string | null;
}

export const libelleVersion = ({ version, commit }: Serveur) =>
    commit ? `Version ${version} (commit ${commit})` : `Version ${version}`;

export const hexa = (v: number) => `0x${v.toString(16).padStart(4, '0')}`;

export type Sens = Ligne['sens'] | 'tous';

/** Les lignes d'un sens dont le sujet ou le résumé contient le texte cherché, sans tenir compte de la casse. */
export function filtrer<T extends Ligne>(lignes: T[], sens: Sens, recherche: string): T[] {
    const cherche = recherche.trim().toLocaleLowerCase('fr');
    return lignes.filter(
        (l) =>
            (sens === 'tous' || l.sens === sens) && `${l.sujet} ${l.resume}`.toLocaleLowerCase('fr').includes(cherche),
    );
}

/** Les noms saisis, séparés par des espaces, des virgules ou des retours à la ligne. */
export const nomsSaisis = (texte: string) => [...new Set(texte.split(/[\s,;]+/).filter(Boolean))];
