import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { MetadataList, MetadataListItem } from '@astryxdesign/core/MetadataList';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { Skeleton } from '@astryxdesign/core/Skeleton';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { VStack } from '@astryxdesign/core/VStack';
import { Hash, RefreshCw } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';

import { Cadre } from '../Cadre';
import { ChoixMachine } from '../ChoixMachine';
import { appeler, libelleEtat, useEtat, raison, type Vue, type VueMachine } from '../etat';
import { useMachineChoisie } from '../machine';
import { Refus } from '../Refus';
import {
    hexa,
    libelleVersion,
    nomsSaisis,
    type EtatSommes,
    type Serveur,
    type Systeme as Fiche,
} from '../systeme/donnees';
import { Journal } from '../systeme/Journal';

const ABSENT = 'Inconnu';
const ATTENTE = [0, 1, 2, 3];
const HAUTEUR_BLOC = 200;

/** Relit la fiche à la demande, et quand la machine a fini de répondre. */
function useFiche(machine: VueMachine) {
    const [fiche, setFiche] = useState<{ systeme: Fiche; sommes: EtatSommes } | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);
    const [chargement, setChargement] = useState(true);
    const [demande, setDemande] = useState(0);
    // Chaque lecture interroge la machine : ne pas recommencer à chaque valeur reçue.
    const occupee = machine.file.total > 0;
    useEffect(() => {
        if (occupee && demande === 0 && fiche) return;
        const abandon = new AbortController();
        const options = { signal: abandon.signal };
        setChargement(true);
        Promise.all([
            appeler<Fiche>('system', machine.id, options),
            appeler<EtatSommes>('checksums', machine.id, options),
        ])
            .then(
                ([systeme, sommes]) => {
                    if (abandon.signal.aborted) return;
                    setFiche({ systeme, sommes });
                    setErreur(null);
                },
                (e: unknown) => {
                    if (!abandon.signal.aborted) setErreur(raison(e));
                },
            )
            .finally(() => {
                if (!abandon.signal.aborted) setChargement(false);
            });
        return () => abandon.abort();
        // oxlint-disable-next-line react/exhaustive-deps -- `fiche` est le résultat, pas une cause
    }, [machine.id, occupee, demande]);
    return { fiche, erreur, chargement, relire: () => setDemande((n) => n + 1) };
}

function Bloc({ titre, children }: { titre: string; children: ReactNode }) {
    return (
        <VStack gap={3}>
            <Heading level={2}>{titre}</Heading>
            {children}
        </VStack>
    );
}

/** Une liste de couples ; ce qui manque se dit, plutôt que de laisser un blanc. */
function Champs({ champs }: { champs: [label: string, valeur: ReactNode][] }) {
    return (
        <MetadataList>
            {champs.map(([label, valeur]) => (
                <MetadataListItem key={label} label={label}>
                    {valeur ?? ABSENT}
                </MetadataListItem>
            ))}
        </MetadataList>
    );
}

const Octets = ({ children }: { children: string }) => (
    <Text type="code" wordBreak="break-all">
        {children}
    </Text>
);

const depuis = (at: number | null) => (at ? <Timestamp value={at} format="relative" isLive /> : 'Jamais');

function Lecture({ blocage, lire }: { blocage: string | null; lire: (noms: string[]) => void }) {
    const [saisie, setSaisie] = useState('');
    const noms = nomsSaisis(saisie);
    return (
        <Bloc titre="Lire une propriété">
            <Text color="secondary">
                Demande à la machine des propriétés par leur nom. Une valeur inconnue est gardée telle quelle dans la
                base.
            </Text>
            <HStack gap={2} vAlign="end" wrap="wrap">
                <TextInput
                    label="Noms"
                    placeholder="d270_serialnumber"
                    value={saisie}
                    onChange={setSaisie}
                    autoCapitalize="off"
                    hasSpellCheck={false}
                />
                <Button
                    label="Lire"
                    icon={<Icon icon={RefreshCw} />}
                    variant="secondary"
                    isDisabled={blocage !== null || !noms.length}
                    tooltip={blocage ?? undefined}
                    onClick={() => lire(noms)}
                />
            </HStack>
        </Bloc>
    );
}

function Machine({ machine }: { machine: VueMachine }) {
    const { fiche, erreur, chargement, relire } = useFiche(machine);
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);
    const blocage = machine.probleme ?? (envoi ? 'Une demande part déjà' : null);
    const bouton = { variant: 'secondary', isDisabled: blocage !== null, tooltip: blocage ?? undefined } as const;
    const { encours, finies } = machine.file;
    const manquee = !encours && finies[0]?.etat === 'echouee' ? finies[0] : null;

    async function demander(chemin: string, corps?: unknown) {
        setEnvoi(true);
        setEchec(null);
        try {
            await appeler(chemin, machine.id, { method: 'POST', corps });
        } catch (e) {
            setEchec(raison(e));
        } finally {
            setEnvoi(false);
        }
    }

    const refus = <Refus titre="Action refusée" raison={echec} />;
    const actions = (
        <VStack gap={4}>
            <HStack gap={2} wrap="wrap">
                <Button
                    label="Actualiser"
                    icon={<Icon icon={RefreshCw} />}
                    variant="primary"
                    isLoading={chargement}
                    onClick={relire}
                />
                <Button {...bouton} label="Lire l'état" onClick={() => void demander('presence', { force: true })} />
                <Button {...bouton} label="Lire le modèle" onClick={() => void demander('model')} />
                <Button {...bouton} label="Lire les sommes de contrôle" onClick={() => void demander('checksums')} />
            </HStack>
            {machine.probleme && <Banner status="warning" title="Lecture impossible" description={machine.probleme} />}
            {erreur && <Banner status="error" title="Fiche indisponible" description={erreur} />}
            {manquee && <Banner status="warning" title={`${manquee.label} : échec`} description={manquee.motif} />}
            {encours && (
                <ProgressBar
                    label={encours.label}
                    value={encours.faits}
                    max={encours.total}
                    hasValueLabel
                    formatValueLabel={(faits, total) => `${faits} sur ${total}`}
                />
            )}
        </VStack>
    );
    if (!fiche) {
        return (
            <VStack gap={8}>
                {actions}
                {refus}
                {!erreur && (
                    <Grid columns={{ minWidth: 320, max: 2 }} gap={8}>
                        {ATTENTE.map((i) => (
                            <Skeleton key={i} index={i} height={HAUTEUR_BLOC} radius={4} />
                        ))}
                    </Grid>
                )}
            </VStack>
        );
    }

    const { deviceSheet, model, identification, network, local, protocol, ota, storage, machineState } = fiche.systeme;
    const { checksums, changed, previous } = fiche.sommes;
    const cloud = ota.cloud.last;
    return (
        <VStack gap={8}>
            {actions}
            {refus}
            {model.fallback && model.detectedKey && (
                <Banner
                    status="warning"
                    title={`Le catalogue de ce modèle (${model.detectedKey}) n'est pas exploitable`}
                    description={`Celui de ${model.type} sert à la place : la liste des boissons peut ne pas correspondre.`}
                />
            )}
            <Grid columns={{ minWidth: 320, max: 2 }} gap={8}>
                <Bloc titre="Module Wi-Fi">
                    <Champs
                        champs={[
                            [
                                'Joignable',
                                local.reachable
                                    ? `Oui (HTTP ${local.status})`
                                    : `Non : ${local.error ?? 'sans réponse'}`,
                            ],
                            ...Object.entries(local.regtoken ?? {}).map(([nom, v]): [string, string] => [
                                nom,
                                String(v),
                            ]),
                        ]}
                    />
                </Bloc>
                <Bloc titre="Modèle">
                    <Champs
                        champs={[
                            ['Modèle lu', identification.detected?.type ?? identification.key],
                            ['Nom', identification.machineName],
                            ['Numéro de série', identification.serial],
                            ['Lu', depuis(identification.at)],
                            ['Catalogue en service', `${model.type} (${model.key})`],
                            ['Boissons', String(model.nBeverages)],
                            ['Profils', String(model.nProfiles)],
                        ]}
                    />
                </Bloc>
                <Bloc titre="État de la machine">
                    <Champs
                        champs={[
                            ['État', machine.monitor ? libelleEtat(machine.monitor.stateByte) : null],
                            ['Lu', depuis(machine.monitor?.at ?? null)],
                            ['Propriétés en base', String(machineState.propsRead)],
                            ['Dernière donnée', depuis(machineState.importedAt)],
                            [
                                'Dernière réponse',
                                machineState.lastDataResponse && <Octets>{machineState.lastDataResponse.hex}</Octets>,
                            ],
                        ]}
                    />
                </Bloc>
                <Bloc titre="Sommes de contrôle">
                    {checksums ? (
                        <Champs
                            champs={[
                                ['Relevées', depuis(checksums.at)],
                                ['Noms', hexa(checksums.names)],
                                ['Recettes personnelles', hexa(checksums.customRecipes)],
                                ...Object.entries(checksums.profiles).map(([p, v]): [string, string] => [
                                    `Profil ${p}`,
                                    hexa(v),
                                ]),
                                [
                                    'Changé depuis le relevé précédent',
                                    previous ? changed.join(', ') || 'Rien' : 'Aucun relevé précédent',
                                ],
                            ]}
                        />
                    ) : (
                        <EmptyState
                            isCompact
                            icon={<Icon icon={Hash} size="lg" />}
                            title="Aucun relevé"
                            description="Les lire dira ce qui a changé sur la machine, sans tout relire."
                        />
                    )}
                </Bloc>
                <Bloc titre="Réseau et protocole">
                    <Champs
                        champs={[
                            ['Adresse de la machine', network.machineIp],
                            ['Adresse annoncée', network.serverIp],
                            ['Port réservé', String(network.serverPort)],
                            ['Génération', network.generation],
                            ['DSN', network.dsn && `${network.dsn} (${network.dsnSource})`],
                            [
                                'Clé LAN',
                                protocol.lanKeySet
                                    ? `Présente, n° ${protocol.lanKeyId ?? '?'} (${protocol.lanKeySource})`
                                    : 'Absente',
                            ],
                            ['Session', protocol.sessionActive ? 'Ouverte' : 'Aucune'],
                            ['Dernière annonce', depuis(protocol.lastRegisterAt)],
                            ['Propriété des demandes', protocol.sendProperty],
                            [
                                'Profil imposé',
                                protocol.activeProfileConfirmed
                                    ? String(protocol.activeProfile)
                                    : 'Aucun par ce serveur',
                            ],
                            ['Chiffrement', protocol.crypto],
                        ]}
                    />
                </Bloc>
                <Bloc titre="Stockage">
                    <Champs
                        champs={[
                            ['Moteur', `SQLite ${storage.sqliteVersion}, schéma v${storage.schemaVersion}`],
                            [
                                'Durabilité',
                                `Journal ${storage.journalMode.toUpperCase()}, synchronous = ${storage.synchronous}`,
                            ],
                            ['Taille', `${Math.round(storage.sizeBytes / 1024).toLocaleString('fr-FR')} Kio`],
                            ['Propriétés', String(storage.counts.props)],
                            ['Compteurs', String(storage.counts.stats)],
                            ['Profils de grains', String(storage.counts.beanSystems)],
                            ['Recettes', String(storage.counts.recipes)],
                            ['Fichier', <Octets key="fichier">{storage.file}</Octets>],
                        ]}
                    />
                </Bloc>
                <Bloc titre="Mises à jour du micrologiciel">
                    <Champs
                        champs={[
                            [
                                'Réclamées par la machine',
                                ota.lanRequests.length ? String(ota.lanRequests.length) : 'Aucune',
                            ],
                            ...ota.lanRequests
                                .slice(0, 5)
                                .map((r): [string, ReactNode] => [
                                    new Date(r.at).toLocaleString('fr-FR'),
                                    `${r.method} ${r.url}`,
                                ]),
                            [
                                'Vérification dans le cloud',
                                cloud
                                    ? `${cloud.updateAvailable ? 'Une image est proposée' : 'Aucune mise à jour'}, le ${new Date(cloud.at).toLocaleDateString('fr-FR')}`
                                    : 'Jamais faite',
                            ],
                        ]}
                    />
                    <Text color="secondary">Ce serveur ne distribue aucun micrologiciel.</Text>
                </Bloc>
                <Bloc titre="Module de référence">
                    <Text color="secondary">
                        Relevé figé du {new Date(deviceSheet.capturedAt).toLocaleDateString('fr-FR')}, commun aux
                        machines équipées de ce module : il ne décrit pas forcément la vôtre.
                    </Text>
                    <Champs
                        champs={[
                            ['Micrologiciel', deviceSheet.firmware.sw_version],
                            ['SDK', deviceSheet.firmware.sdk],
                            ['Module', String(deviceSheet.hardware['model'])],
                            ['Plateforme', String(deviceSheet.hardware['platform'])],
                        ]}
                    />
                </Bloc>
            </Grid>
            <Bloc titre="Constats sur ce module">
                {deviceSheet.findings.map((c) => (
                    <VStack key={c.title}>
                        <Text weight="semibold">{c.level === 'warn' ? `Attention : ${c.title}` : c.title}</Text>
                        <Text color="secondary" wordBreak="break-word">
                            {c.detail}
                        </Text>
                    </VStack>
                ))}
            </Bloc>
            <Lecture blocage={blocage} lire={(props) => void demander('read', { props })} />
        </VStack>
    );
}

export default function Systeme({ vue: initiale, serveur }: { vue: Vue; serveur: Serveur }) {
    const { vue, branche } = useEtat(initiale);
    const { machine, choisir } = useMachineChoisie(vue.machines);

    return (
        <Cadre
            titre="Système"
            branche={branche}
            description="La fiche technique du serveur et de la machine. Rien ici n'agit sur la machine."
        >
            <Text type="supporting">{libelleVersion(serveur)}</Text>
            <ChoixMachine machines={vue.machines} machine={machine} onChoisir={choisir} />
            {machine && <Machine key={machine.id} machine={machine} />}
            <Journal vue={vue} />
        </Cadre>
    );
}
