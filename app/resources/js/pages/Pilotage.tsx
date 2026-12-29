import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { MetadataList, MetadataListItem } from '@astryxdesign/core/MetadataList';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { StatusDot } from '@astryxdesign/core/StatusDot';
import { pixel, proportional, Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { VStack } from '@astryxdesign/core/VStack';
import { CirclePause, Radio } from 'lucide-react';
import { useMemo, useState } from 'react';

import {
    AGE_PERIME,
    AGE_PROGRESSION,
    appeler,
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
    raison,
} from '../etat';
import { Cadre, TELEPHONE } from '../Cadre';
import { Refus } from '../Refus';

const SENS = { entrant: 'Reçu', sortant: 'Envoyé', systeme: 'Serveur' } as const;

const detail = (l: Ligne) => (l.repetitions > 1 ? `${l.resume} (×${l.repetitions})` : l.resume);

/** Utile seulement quand il y a de quoi confondre. */
const COLONNE_MACHINE = { key: 'qui', header: 'Machine', width: pixel(128) };

const COLONNE_HEURE = {
    key: 'at',
    header: 'Heure',
    width: pixel(88),
    renderCell: (l: Ligne) => (
        <Timestamp value={new Date(l.at).toISOString()} format="system_time" hasTooltip={false} />
    ),
};
const COLONNES = [
    COLONNE_HEURE,
    { key: 'sens', header: 'Sens', width: pixel(88), renderCell: (l: Ligne) => SENS[l.sens] },
    { key: 'sujet', header: 'Sujet', width: pixel(112) },
    {
        key: 'resume',
        header: 'Détail',
        width: proportional(1, { minWidth: 200 }),
        renderCell: detail,
    },
];

/** Sur un téléphone, le détail passe sous le reste : rien à faire défiler de côté. */
const colonnesTelephone = (plusieurs: boolean) => [
    COLONNE_HEURE,
    {
        key: 'resume',
        header: 'Échange',
        width: proportional(1),
        renderCell: (l: Ligne & { qui: string }) => (
            <VStack>
                <Text type="supporting" color="secondary">
                    {[plusieurs && l.qui, SENS[l.sens], l.sujet].filter(Boolean).join(' · ')}
                </Text>
                <Text wordBreak="break-word">{detail(l)}</Text>
            </VStack>
        ),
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
            <VStack gap={0.5}>
                <HStack gap={2} vAlign="center">
                    <StatusDot variant={ton} label={perime ? 'État ancien' : 'État actuel'} />
                    <Text type="display-3" weight="semibold">
                        {libelleEtat(monitor.stateByte)}
                    </Text>
                </HStack>
                <Text type="supporting" color="secondary">
                    lu <Timestamp value={new Date(monitor.at).toISOString()} format="relative" isLive />
                </Text>
            </VStack>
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
            recevoir(await appeler<Vue>('ecoute', machine.id, { method: ecoute ? 'DELETE' : 'POST' }));
        } catch (e) {
            setEchec(raison(e));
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
                    icon={<Icon icon={ecoute ? CirclePause : Radio} />}
                    variant={ecoute ? 'secondary' : 'primary'}
                    isLoading={envoi}
                    isDisabled={machine.probleme !== null}
                    onClick={() => void basculer()}
                />
            </HStack>
            {machine.probleme && <Banner status="warning" title="Écoute impossible" description={machine.probleme} />}
            <Refus titre="Action refusée" raison={echec} />
            <Grid columns={{ minWidth: 320, max: 2 }} gap={6}>
                {machine.monitor ? (
                    <Card padding={5}>
                        <Etat monitor={machine.monitor} maintenant={maintenant} />
                    </Card>
                ) : (
                    <EmptyState
                        icon={<Icon icon={Radio} size="lg" />}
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
    const plusieurs = vue.machines.length > 1;
    const telephone = useMediaQuery(TELEPHONE);
    const colonnes = plusieurs ? [COLONNE_HEURE, COLONNE_MACHINE, ...COLONNES.slice(1)] : COLONNES;

    return (
        <Cadre
            titre="Pilotage"
            branche={branche}
            description="L'écoute dure cinq minutes et prend la place de l'application officielle ou d'un autre serveur."
        >
            {!vue.commandes && (
                <Banner
                    status="info"
                    title="Lecture seule"
                    description="Ce serveur refuse les préparations et les réglages : COFFEELINK_COMMANDES est désactivé."
                />
            )}
            {vue.machines.map((m) => (
                <Machine key={m.id} machine={m} port={vue.port} recevoir={recevoir} />
            ))}
            <VStack gap={4}>
                <Heading level={2}>Journal</Heading>
                {journal.length ? (
                    <Table
                        data={journal}
                        columns={telephone ? colonnesTelephone(plusieurs) : colonnes}
                        idKey="id"
                        density="compact"
                    />
                ) : (
                    <EmptyState isCompact title="Journal vide" />
                )}
            </VStack>
        </Cadre>
    );
}
