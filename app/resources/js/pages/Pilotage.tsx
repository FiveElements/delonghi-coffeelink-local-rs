import { AppShell } from '@astryxdesign/core/AppShell';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { MetadataList, MetadataListItem } from '@astryxdesign/core/MetadataList';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { Section } from '@astryxdesign/core/Section';
import { StatusDot } from '@astryxdesign/core/StatusDot';
import { pixel, proportional, Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { TopNav, TopNavHeading } from '@astryxdesign/core/TopNav';
import { VStack } from '@astryxdesign/core/VStack';
import { Head } from '@inertiajs/react';
import { useMemo, useState } from 'react';

import {
    AGE_PERIME,
    AGE_PROGRESSION,
    journalCommun,
    libelleAlarme,
    libelleEtape,
    libelleEtat,
    nomMachine,
    useEtat,
    useMaintenant,
    type Ligne,
    type Monitor,
    type Vue,
    type VueMachine,
} from '../etat';

const SENS = { entrant: 'Reçu', sortant: 'Envoyé', systeme: 'Serveur' } as const;

/** Utile seulement quand il y a de quoi confondre. */
const COLONNE_MACHINE = { key: 'qui', header: 'Machine', width: pixel(128) };

const COLONNES = [
    {
        key: 'at',
        header: 'Heure',
        width: pixel(88),
        renderCell: (l: Ligne) => (
            <Timestamp value={new Date(l.at).toISOString()} format="system_time" hasTooltip={false} />
        ),
    },
    { key: 'sens', header: 'Sens', width: pixel(88), renderCell: (l: Ligne) => SENS[l.sens] },
    { key: 'sujet', header: 'Sujet', width: pixel(112) },
    {
        key: 'resume',
        header: 'Détail',
        width: proportional(1, { minWidth: 200 }),
        renderCell: (l: Ligne) => (l.repetitions > 1 ? `${l.resume} (×${l.repetitions})` : l.resume),
    },
];

function Etat({ monitor, maintenant }: { monitor: Monitor; maintenant: number }) {
    const age = maintenant - monitor.at;
    const perime = age > AGE_PERIME;
    const enCours = monitor.auRepos === false && age < AGE_PROGRESSION;
    const alarmes = monitor.alarms.filter((a) => !a.ignored);
    const ton = perime || monitor.stateByte === 0x04 ? 'neutral' : monitor.stateByte === 0x00 ? 'warning' : 'success';
    return (
        <VStack gap={4}>
            <HStack gap={2} vAlign="center">
                <StatusDot variant={ton} label={perime ? 'État ancien' : 'État actuel'} />
                <Text type="large" weight="semibold">
                    {libelleEtat(monitor.stateByte)}
                </Text>
                <Text color="secondary">
                    lu <Timestamp value={new Date(monitor.at).toISOString()} format="relative" isLive />
                </Text>
            </HStack>
            {enCours && (
                <ProgressBar
                    label={libelleEtape(monitor.etapeCle)}
                    value={monitor.pourcent ?? 0}
                    isIndeterminate={monitor.pourcent === null}
                    hasValueLabel
                />
            )}
            <MetadataList>
                <MetadataListItem label="Alarmes">
                    {alarmes.length ? alarmes.map(libelleAlarme).join(', ') : 'Aucune'}
                </MetadataListItem>
                <MetadataListItem label="Capteurs actifs">
                    {monitor.switches.map((c) => c.label).join(', ') || 'Aucun'}
                </MetadataListItem>
            </MetadataList>
        </VStack>
    );
}

function Instant({ valeur, absent }: { valeur: number | null; absent: string }) {
    if (valeur === null) return absent;
    return <Timestamp value={new Date(valeur).toISOString()} format="relative" isLive />;
}

function Machine({ machine, port, recevoir }: { machine: VueMachine; port: number; recevoir: (vue: Vue) => void }) {
    const maintenant = useMaintenant();
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);
    const ecoute = machine.ecouteJusqua !== null && machine.ecouteJusqua > maintenant;

    async function basculer() {
        setEnvoi(true);
        setEchec(null);
        try {
            const adresse = `/api/ecoute?machine=${encodeURIComponent(machine.id)}`;
            const reponse = await fetch(adresse, { method: ecoute ? 'DELETE' : 'POST' });
            const corps = (await reponse.json()) as Vue | { error: string };
            if ('error' in corps) setEchec(corps.error);
            else recevoir(corps);
        } catch {
            setEchec('Le serveur ne répond pas.');
        } finally {
            setEnvoi(false);
        }
    }

    return (
        <VStack gap={4}>
            <HStack gap={4} justify="between" vAlign="center" wrap="wrap">
                <Heading level={2}>{nomMachine(machine)}</Heading>
                <Button
                    label={ecoute ? "Arrêter l'écoute" : 'Écouter la machine'}
                    variant={ecoute ? 'secondary' : 'primary'}
                    isLoading={envoi}
                    isDisabled={machine.probleme !== null}
                    onClick={() => void basculer()}
                />
            </HStack>
            {machine.probleme && <Banner status="warning" title="Écoute impossible" description={machine.probleme} />}
            {echec && <Banner status="error" title="Action refusée" description={echec} />}
            <Grid columns={{ minWidth: 320, max: 2 }} gap={6}>
                {machine.monitor ? (
                    <Etat monitor={machine.monitor} maintenant={maintenant} />
                ) : (
                    <EmptyState
                        isCompact
                        title="Aucun état reçu"
                        description="Lancez l'écoute : la machine enverra son état en se connectant."
                    />
                )}
                <MetadataList>
                    <MetadataListItem label="Écoute">{ecoute ? 'En cours' : 'Arrêtée'}</MetadataListItem>
                    <MetadataListItem label="Session LAN">
                        <Instant valeur={machine.sessionDepuis} absent="Jamais établie" />
                    </MetadataListItem>
                    <MetadataListItem label="Dernier contact">
                        <Instant valeur={machine.dernierContact} absent="Aucun" />
                    </MetadataListItem>
                    <MetadataListItem label="Port de la machine">{port ? String(port) : 'Fermé'}</MetadataListItem>
                    <MetadataListItem label="Numéro de série">{machine.dsn ?? 'Inconnu'}</MetadataListItem>
                </MetadataList>
            </Grid>
        </VStack>
    );
}

export default function Pilotage({ vue: initiale }: { vue: Vue }) {
    const { vue, branche, recevoir } = useEtat(initiale);
    const journal = useMemo(() => journalCommun(vue), [vue]);
    const colonnes = vue.machines.length > 1 ? [COLONNES[0], COLONNE_MACHINE, ...COLONNES.slice(1)] : COLONNES;

    return (
        <AppShell topNav={<TopNav label="Navigation principale" heading={<TopNavHeading heading="De'Longhi LAN" />} />}>
            <Head title="Pilotage" />
            <Section variant="transparent" padding={6}>
                <VStack gap={6}>
                    <VStack gap={1}>
                        <Heading level={1}>Pilotage</Heading>
                        <Text color="secondary">
                            Prototype en lecture seule. L'écoute dure cinq minutes et prend la place de l'application
                            officielle ou d'un autre serveur.
                        </Text>
                    </VStack>
                    {!branche && (
                        <Banner
                            status="warning"
                            title="Liaison avec le serveur perdue : cet écran n'est plus à jour."
                        />
                    )}
                    {vue.machines.map((m) => (
                        <Machine key={m.id} machine={m} port={vue.port} recevoir={recevoir} />
                    ))}
                    <VStack gap={4}>
                        <Heading level={2}>Journal</Heading>
                        {journal.length ? (
                            <Table data={journal} columns={colonnes} idKey="id" density="compact" />
                        ) : (
                            <EmptyState isCompact title="Journal vide" />
                        )}
                    </VStack>
                </VStack>
            </Section>
        </AppShell>
    );
}
