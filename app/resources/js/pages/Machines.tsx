import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Divider } from '@astryxdesign/core/Divider';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { MetadataList, MetadataListItem } from '@astryxdesign/core/MetadataList';
import { StatusDot } from '@astryxdesign/core/StatusDot';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { VStack } from '@astryxdesign/core/VStack';
import { useState } from 'react';

import { useLecture } from '../boissons';
import { Cadre } from '../Cadre';
import { appeler, useEtat, raison, type Vue, type VueMachine } from '../etat';
import { retenirMachine, useMachineChoisie } from '../machine';
import { Configuration, type Compte } from '../machines/Configuration';
import {
    compter,
    direCle,
    direRetrait,
    direSonde,
    versionParc,
    type Parc,
    type Rapport,
    type ReponseAdresse,
    type ReponseCle,
    type ReponseRetrait,
    type Resume,
    type Sonde,
} from '../machines/donnees';
import { Refus } from '../Refus';

/** Ces adresses de l'API ne concernent aucune machine en particulier. */
const TOUTES = '';

interface Demande {
    titre: string;
    description: string;
    action: string;
    confirmer: () => Promise<Rapport>;
}

interface PropsFiche {
    machine: Resume;
    etat: VueMachine | undefined;
    parDefaut: boolean;
    affichee: boolean;
    /** La dernière ne se retire pas : elle se vide. */
    seule: boolean;
    occupe: boolean;
    onConfigurer: () => void;
    onAfficher: () => void;
    onParDefaut: () => void;
    onLireModele: () => void;
    onRetirer: () => void;
}

function Fiche({ machine: m, etat, parDefaut, affichee, seule, occupe, ...agir }: PropsFiche) {
    const roles = [m.id !== m.label && m.id, parDefaut && 'par défaut', affichee && !seule && 'affichée'];
    const doublon = m.duplicates.some((d) => d.reason === 'dsn') ? 'même numéro de série' : 'même adresse';
    const jumelles = m.duplicates.map((d) => d.label).join(', ');
    return (
        <VStack gap={4}>
            <HStack gap={4} justify="between" vAlign="center" wrap="wrap">
                <VStack gap={1}>
                    <Heading level={2}>{m.label}</Heading>
                    <HStack gap={2} vAlign="center">
                        <StatusDot
                            variant={m.ready ? 'success' : 'warning'}
                            label={m.ready ? 'Configurée' : 'Incomplète'}
                        />
                        <Text color="secondary">
                            {[m.ready ? 'Configurée' : 'À configurer', ...roles].filter(Boolean).join(' · ')}
                        </Text>
                    </HStack>
                </VStack>
                <HStack gap={2} wrap="wrap">
                    {!affichee && <Button label="Afficher celle-ci" isDisabled={occupe} onClick={agir.onAfficher} />}
                    {!parDefaut && <Button label="Définir par défaut" isDisabled={occupe} onClick={agir.onParDefaut} />}
                    <Button
                        label={`Configurer ${m.label}`}
                        variant={m.ready ? 'secondary' : 'primary'}
                        onClick={agir.onConfigurer}
                    >
                        Configurer
                    </Button>
                    <Button
                        label={seule ? 'Tout effacer' : `Supprimer ${m.label}`}
                        variant="destructive"
                        isDisabled={occupe}
                        onClick={agir.onRetirer}
                    >
                        {seule ? 'Tout effacer' : 'Supprimer'}
                    </Button>
                </HStack>
            </HStack>
            {jumelles && (
                <Banner
                    status="warning"
                    title={`Même appareil que ${jumelles} (${doublon})`}
                    description="Une seule des deux entrées recevra la session, l'autre restera muette. Supprimer celle qui est en trop."
                />
            )}
            {m.model.matchesCatalog === false && (
                <Banner
                    status="warning"
                    title={`Le catalogue du modèle ${m.model.key} n'est pas exploitable`}
                    description={`Celui de ${m.model.catalogType} sert à sa place : la liste des boissons peut ne pas correspondre.`}
                />
            )}
            <MetadataList>
                <MetadataListItem label="Adresse">
                    {m.ip ? `${m.ip} (${m.ipSource})` : 'Non configurée'}
                </MetadataListItem>
                <MetadataListItem label="Clé LAN">
                    {m.lanKeySet ? `Numéro ${m.lanKeyId ?? 'inconnu'} (${m.lanKeySource})` : 'Absente'}
                </MetadataListItem>
                <MetadataListItem label="Numéro de série">
                    {m.dsn ? `${m.dsn} (${m.dsnSource})` : 'Inconnu'}
                </MetadataListItem>
                <MetadataListItem label="Modèle">
                    {m.model.key ? `${m.model.catalogType} · ${m.model.catalogBeverages} boissons` : 'Pas encore lu'}
                </MetadataListItem>
                <MetadataListItem label="Données lues">
                    {compter(m.counts)}
                    {m.importedAt !== null && (
                        <>
                            , le <Timestamp value={new Date(m.importedAt).toISOString()} format="system_date_time" />
                        </>
                    )}
                </MetadataListItem>
            </MetadataList>
            <HStack gap={3} vAlign="center" wrap="wrap">
                <Button
                    label={m.model.key ? 'Relire le modèle' : 'Lire le modèle'}
                    size="sm"
                    isLoading={m.reading !== null}
                    isDisabled={occupe || !etat || etat.probleme !== null}
                    tooltip={etat?.probleme ?? undefined}
                    onClick={agir.onLireModele}
                />
                {m.reading && (
                    <Text color="secondary">
                        {m.reading.label} : encore {m.reading.remaining}
                    </Text>
                )}
            </HStack>
        </VStack>
    );
}

function Ajout({ occupe, onAjouter }: { occupe: boolean; onAjouter: (nom: string, ip: string) => Promise<boolean> }) {
    const [nom, setNom] = useState('');
    const [ip, setIp] = useState('');
    async function ajouter() {
        if (occupe || !(await onAjouter(nom, ip))) return;
        setNom('');
        setIp('');
    }
    return (
        <VStack gap={4}>
            <Heading level={2}>Ajouter une machine</Heading>
            <HStack gap={3} vAlign="end" wrap="wrap">
                <TextInput
                    label="Nom (facultatif)"
                    placeholder="Cuisine"
                    value={nom}
                    onChange={setNom}
                    onEnter={() => void ajouter()}
                />
                <TextInput
                    label="Adresse (facultative)"
                    placeholder="192.168.1.42"
                    value={ip}
                    onChange={setIp}
                    onEnter={() => void ajouter()}
                    inputMode="url"
                    autoComplete="off"
                    autoCapitalize="none"
                    hasAutoCorrect={false}
                    hasSpellCheck={false}
                />
                <Button label="Ajouter" isLoading={occupe} onClick={() => void ajouter()} />
            </HStack>
        </VStack>
    );
}

export default function Machines({ vue: initiale }: { vue: Vue }) {
    const { vue, branche } = useEtat(initiale);
    const { machine: affichee, choisir } = useMachineChoisie(vue.machines);
    // Un oubli de session ne se voit pas dans l'état poussé : chaque action relit aussi.
    const [actions, setActions] = useState(0);
    const version = `${versionParc(vue)}#${actions}`;
    const parc = useLecture<Parc>('machines', TOUTES, version);
    const session = useLecture<{ set: boolean; at: number | null }>('cloudsession', TOUTES, version);

    const [ouverte, setOuverte] = useState<string | null>(null);
    const [demande, setDemande] = useState<Demande | null>(null);
    const [occupe, setOccupe] = useState(false);
    const [rapport, setRapport] = useState<Rapport | null>(null);
    const machines = parc.donnees?.machines ?? [];
    const configuree = machines.find((m) => m.id === ouverte);

    /** Une action à la fois ; son compte rendu, ou son refus, s'affiche. Rend vrai si elle a abouti. */
    async function agir(action: () => Promise<Rapport>) {
        setOccupe(true);
        setRapport(null);
        try {
            setRapport(await action());
            return true;
        } catch (e) {
            setRapport({ status: 'error', title: 'Action refusée', description: raison(e) });
            return false;
        } finally {
            setOccupe(false);
            setActions((n) => n + 1);
        }
    }
    const poster = <T,>(chemin: string, machine: string, corps: object = {}) =>
        appeler<T>(chemin, machine, { method: 'POST', corps });
    const effacer = <T,>(chemin: string, machine: string) => appeler<T>(chemin, machine, { method: 'DELETE' });

    const modifier = (m: Resume, corps: object, titre: (nom: string) => string) =>
        agir(async () => {
            const r = await poster<{ machine: Resume }>(`machines/${m.id}`, m.id, corps);
            return { status: 'success', title: titre(r.machine.label) };
        });

    const ajouter = (label: string, ip: string) =>
        agir(async () => {
            const r = await poster<{ machine: Resume; probe: Sonde | null }>('machines', TOUTES, { label, ip });
            const quoi = `${r.machine.label} ajoutée`;
            if (r.probe) return direSonde(quoi, r.probe, r.machine.dsn);
            return { status: 'success', title: quoi, description: 'Il reste à donner son adresse, puis sa clé LAN.' };
        });

    const definirAdresse = (m: Resume, ip: string) =>
        agir(async () => {
            const r = await poster<ReponseAdresse>('machine', m.id, { ip });
            return direSonde(`Adresse ${r.ip} enregistrée`, r.probe, r.dsn, r.initialRead);
        });

    async function demanderCle(m: Resume, { email, password, remember }: Compte) {
        await agir(async () => {
            const corps = email || password ? { email, password, remember } : {};
            return direCle(await poster<ReponseCle>('lankey', m.id, corps), remember);
        });
    }

    const lireModele = (m: Resume) =>
        agir(async () => {
            await poster('model', m.id);
            return {
                status: 'success',
                title: 'Lecture du modèle demandée',
                description:
                    "La machine répondra en se connectant. L'écoute prend la place de l'application officielle.",
            };
        });

    function retirer(m: Resume) {
        const seule = machines.length <= 1;
        setDemande({
            titre: seule ? `Tout effacer sur « ${m.label} » ?` : `Supprimer « ${m.label} » ?`,
            description: `Son adresse, sa clé LAN et ce qui a été lu sur elle partent : ${compter(m.counts)}. ${
                seule
                    ? "C'est la dernière machine : elle reste dans la liste, vide, et la session du compte est oubliée."
                    : 'Les autres machines ne changent pas.'
            }`,
            action: seule ? 'Tout effacer' : 'Supprimer',
            confirmer: async () => {
                const r = await effacer<ReponseRetrait>(`machines/${m.id}`, m.id);
                setOuverte(null);
                if (!r.reset && affichee?.id === m.id) {
                    const autre = machines.find((x) => x.id !== m.id);
                    if (autre) choisir(autre.id);
                    // Les autres pages repartiront de la machine par défaut.
                    retenirMachine(null);
                }
                return direRetrait(m.label, r);
            },
        });
    }

    function oublier(m: Resume, quoi: 'machine' | 'lankey') {
        const adresse = quoi === 'machine';
        setDemande({
            titre: adresse ? "Oublier l'adresse ?" : 'Oublier la clé LAN ?',
            description: `Ce serveur ne pourra plus parler à « ${m.label} », et abandonne ce qui lui était demandé. ${
                adresse ? 'Il suffira de la ressaisir.' : 'Il faudra la redemander au compte De’Longhi.'
            }`,
            action: 'Oublier',
            confirmer: async () => {
                await effacer(quoi, m.id);
                return { status: 'success', title: adresse ? 'Adresse oubliée' : 'Clé LAN oubliée' };
            },
        });
    }

    function oublierSession() {
        setDemande({
            titre: 'Oublier la session du compte ?',
            description: 'Le mot de passe sera redemandé pour récupérer une clé.',
            action: 'Oublier',
            confirmer: async () => {
                await effacer('cloudsession', TOUTES);
                return { status: 'success', title: 'Session du compte oubliée' };
            },
        });
    }

    const serveur = parc.donnees?.server;
    return (
        <Cadre
            titre="Machines"
            branche={branche}
            description="Adresse, clé LAN et données lues sont propres à chaque machine à café."
        >
            {rapport &&
                !configuree &&
                (rapport.status === 'error' ? (
                    <Refus titre={rapport.title} raison={rapport.description ?? null} />
                ) : (
                    <Banner {...rapport} />
                ))}
            {parc.erreur && <Banner status="error" title="Liste indisponible" description={parc.erreur} />}
            {serveur?.problem && (
                <Banner
                    status="warning"
                    title="Aucune machine ne peut joindre ce serveur"
                    description={serveur.problem}
                />
            )}
            {machines.map((m) => (
                <VStack gap={6} key={m.id}>
                    <Fiche
                        machine={m}
                        etat={vue.machines.find((v) => v.id === m.id)}
                        parDefaut={m.id === parc.donnees?.defaultId}
                        affichee={m.id === affichee?.id}
                        seule={machines.length <= 1}
                        occupe={occupe}
                        onConfigurer={() => {
                            setRapport(null);
                            setOuverte(m.id);
                        }}
                        onAfficher={() => choisir(m.id)}
                        onParDefaut={() =>
                            void modifier(
                                m,
                                { makeDefault: true },
                                (nom) => `${nom} est maintenant la machine par défaut`,
                            )
                        }
                        onLireModele={() => void lireModele(m)}
                        onRetirer={() => retirer(m)}
                    />
                    <Divider />
                </VStack>
            ))}
            <Ajout occupe={occupe} onAjouter={ajouter} />
            <Divider />
            <VStack gap={4}>
                <Heading level={2}>Ce serveur</Heading>
                <MetadataList>
                    <MetadataListItem label="Adresse annoncée">
                        {serveur?.ip ? `${serveur.ip}:${serveur.port}` : 'Non définie'}
                    </MetadataListItem>
                    <MetadataListItem label="Session du compte">
                        {session.donnees?.set && session.donnees.at !== null ? (
                            <>
                                Mémorisée le{' '}
                                <Timestamp
                                    value={new Date(session.donnees.at).toISOString()}
                                    format="system_date_time"
                                />
                            </>
                        ) : (
                            'Aucune'
                        )}
                    </MetadataListItem>
                </MetadataList>
                {session.donnees?.set && (
                    <HStack>
                        <Button label="Oublier la session" size="sm" isDisabled={occupe} onClick={oublierSession} />
                    </HStack>
                )}
                <Text color="secondary">
                    Les machines se distinguent par leur adresse. MACHINE_IP, LANIP_KEY et MACHINE_DSN ne décrivent que
                    la première.
                </Text>
            </VStack>
            {configuree && (
                <Configuration
                    key={configuree.id}
                    machine={configuree}
                    session={session.donnees?.set ?? false}
                    occupe={occupe}
                    rapport={rapport}
                    onFermer={() => {
                        setRapport(null);
                        setOuverte(null);
                    }}
                    onRenommer={(label) => void modifier(configuree, { label }, (nom) => `Renommée en « ${nom} »`)}
                    onAdresse={(ip) => void definirAdresse(configuree, ip)}
                    onOublierAdresse={() => oublier(configuree, 'machine')}
                    onCle={(compte) => demanderCle(configuree, compte)}
                    onOublierCle={() => oublier(configuree, 'lankey')}
                />
            )}
            {demande && (
                <AlertDialog
                    isOpen
                    onOpenChange={(reste) => !reste && !occupe && setDemande(null)}
                    title={demande.titre}
                    description={demande.description}
                    cancelLabel="Annuler"
                    actionLabel={demande.action}
                    isActionLoading={occupe}
                    onAction={() => void agir(demande.confirmer).then(() => setDemande(null))}
                />
            )}
        </Cadre>
    );
}
