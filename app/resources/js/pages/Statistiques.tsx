import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Collapsible } from '@astryxdesign/core/Collapsible';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { Selector } from '@astryxdesign/core/Selector';
import { pixel, proportional, Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { VStack } from '@astryxdesign/core/VStack';
import { useState, type ReactNode } from 'react';

import { Cadre } from '../Cadre';
import { useStatistiques } from '../compteurs';
import { appeler, nomMachine, useEtat, type Vue, type VueMachine } from '../etat';
import { Copier } from '../statistiques/Copier';
import {
    avecUnite,
    inconnus,
    libelle,
    nomDuCompteur,
    nombre,
    repartir,
    type Connu,
    type Mot,
    type Nomme,
    type Releve,
} from '../statistiques/donnees';

const instant = (at: number) => <Timestamp value={at} format="system_date" hasTooltip={false} />;

type Ligne<T> = T & Record<string, unknown>;

const COLONNES_CONNUS = [
    {
        key: 'key',
        header: 'Compteur',
        width: proportional(1, { minWidth: 140 }),
        renderCell: (c: Ligne<Connu>) => libelle(c.key),
    },
    { key: 'id', header: 'Id', width: pixel(64), align: 'end' as const },
    {
        key: 'value',
        header: 'Valeur',
        width: pixel(96),
        align: 'end' as const,
        renderCell: (c: Ligne<Connu>) => avecUnite(c.value, c.unit),
    },
    { key: 'at', header: 'Relevé', width: pixel(104), renderCell: (c: Ligne<Connu>) => instant(c.at) },
];

const COLONNES_INCONNUS = [
    { key: 'id', header: 'Id', width: proportional(1, { minWidth: 80 }) },
    {
        key: 'valeur',
        header: 'Valeur',
        width: proportional(1, { minWidth: 120 }),
        align: 'end' as const,
        renderCell: (c: Ligne<{ id: number; valeur: number }>) => nombre(c.valeur),
    },
];

const COLONNES_MOTS = [
    { key: 'id', header: 'Id', width: pixel(64) },
    {
        key: 'key',
        header: 'Sens',
        width: proportional(1, { minWidth: 140 }),
        renderCell: (m: Ligne<Mot>) => (m.key ? libelle(m.key) : 'Inconnu'),
    },
    {
        key: 'value',
        header: 'Valeur',
        width: pixel(128),
        align: 'end' as const,
        renderCell: (m: Ligne<Mot>) => avecUnite(m.value, m.unit),
    },
];

const COLONNES_NOMMES = [
    {
        key: 'prop',
        header: 'Compteur',
        width: proportional(1, { minWidth: 180 }),
        renderCell: (c: Ligne<Nomme>) => (
            <VStack>
                <Text>{nomDuCompteur(c)}</Text>
                <Text type="supporting" color="secondary" wordBreak="break-all">
                    {c.prop}
                    {c.source === 'eletta' && ' · nom relevé sur une Eletta Explore'}
                </Text>
                {c.breakdown && (
                    <Text type="supporting" color="secondary">
                        {Object.entries(c.breakdown)
                            .map(([nom, v]) => `${nom} : ${String(v)}`)
                            .join(', ')}
                    </Text>
                )}
            </VStack>
        ),
    },
    {
        key: 'value',
        header: 'Valeur',
        width: pixel(96),
        align: 'end' as const,
        renderCell: (c: Ligne<Nomme>) => (c.value === null ? 'Illisible' : avecUnite(c.value, c.unit)),
    },
    { key: 'at', header: 'Relevé', width: pixel(104), renderCell: (c: Ligne<Nomme>) => instant(c.at) },
];

function Bloc({
    titre,
    aide,
    action,
    children,
}: {
    titre: string;
    aide?: string;
    action?: ReactNode;
    children: ReactNode;
}) {
    return (
        <VStack gap={3}>
            <HStack gap={3} justify="between" vAlign="center" wrap="wrap">
                <Heading level={2}>{titre}</Heading>
                {action}
            </HStack>
            {aide && <Text color="secondary">{aide}</Text>}
            {children}
        </VStack>
    );
}

function Boissons({ stats }: { stats: Record<string, number> }) {
    const { categories, total, partiel } = repartir(stats);
    if (!categories.length) return null;
    const max = Math.max(1, ...categories.map((c) => c.valeur));
    return (
        <Bloc titre="Boissons préparées">
            <VStack gap={1}>
                <Text type="display-2" hasTabularNumbers>
                    {nombre(total)}
                </Text>
                <Text color="secondary">
                    {partiel
                        ? "Somme partielle : certaines catégories n'ont pas encore été lues."
                        : 'Somme des catégories ci-dessous : la machine ne donne pas ce total.'}
                </Text>
            </VStack>
            {categories.map((c) => (
                <ProgressBar
                    key={c.cle}
                    label={c.nom}
                    value={c.valeur}
                    max={max}
                    hasValueLabel
                    formatValueLabel={(v) => nombre(v)}
                />
            ))}
        </Bloc>
    );
}

function Nommes({ releve, bloque, lire }: { releve: Releve; bloque: boolean; lire: (portee: 'app' | 'tous') => void }) {
    const lus = releve.named.filter((c) => !c.absent);
    const absents = releve.named.filter((c) => c.absent);
    const { app, tous } = releve.namedScopes;
    const familles = [
        { titre: 'Usage', lignes: lus.filter((c) => c.famille === 'usage') },
        { titre: 'Entretien', lignes: lus.filter((c) => c.famille === 'entretien') },
    ];
    return (
        <Bloc
            titre="Compteurs nommés"
            aide="Des propriétés dont le nom dit ce qu'elles comptent. Chaque nom coûte une visite de la machine ; ceux qu'elle n'a pas ne sont demandés qu'une fois."
            action={
                lus.length > 0 && (
                    <Copier
                        label="Copier les compteurs nommés"
                        lignes={[
                            ['Compteur', 'Propriété', 'Valeur', 'Unité', 'Source'],
                            ...lus.map((c) => [nomDuCompteur(c), c.prop, c.value ?? '', c.unit ?? '', c.source]),
                        ]}
                    />
                )
            }
        >
            <HStack gap={2} wrap="wrap">
                <Button
                    label={`Lire les ${app} de l'application`}
                    variant="secondary"
                    isDisabled={bloque}
                    onClick={() => lire('app')}
                />
                <Button
                    label={`Essayer les ${tous} noms connus`}
                    variant="ghost"
                    isDisabled={bloque}
                    onClick={() => lire('tous')}
                />
            </HStack>
            {familles.map(
                ({ titre, lignes }) =>
                    lignes.length > 0 && (
                        <VStack key={titre} gap={2}>
                            <Heading level={3}>{titre}</Heading>
                            <Table
                                data={lignes as Ligne<Nomme>[]}
                                columns={COLONNES_NOMMES}
                                idKey="prop"
                                density="compact"
                            />
                        </VStack>
                    ),
            )}
            {!lus.length && <EmptyState isCompact title="Aucun compteur nommé lu" />}
            {absents.length > 0 && (
                <Collapsible trigger={`${absents.length} nom(s) absent(s) sur cette machine`} defaultIsOpen={false}>
                    <Text color="secondary" wordBreak="break-all">
                        {absents.map((c) => c.prop).join(', ')}
                    </Text>
                </Collapsible>
            )}
        </Bloc>
    );
}

function Machine({ machine }: { machine: VueMachine }) {
    const { statistiques: releve, erreur } = useStatistiques<Releve>(machine.id, machine.enregistrements);
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);
    const [info, setInfo] = useState<string | null>(null);
    const { encours, attente, finies } = machine.file;
    const manquee = !encours && finies[0]?.etat === 'echouee' ? finies[0] : null;
    const bloque = machine.probleme !== null || envoi || machine.file.total > 0;

    async function demander(corps: { ranges: [number, number][]; sync: true } | { named: string }) {
        setEnvoi(true);
        setEchec(null);
        setInfo(null);
        try {
            const r = await appeler<{ empty?: boolean; skipped?: number }>('stats', machine.id, {
                method: 'POST',
                corps,
            });
            if (r.empty) setInfo('Rien à lire : la machine a déjà répondu qu’elle n’a aucun de ces compteurs.');
            else if (r.skipped) setInfo(`${r.skipped} nom(s) déjà connus absents ne sont pas redemandés.`);
        } catch (e) {
            setEchec((e as Error).message);
        } finally {
            setEnvoi(false);
        }
    }

    const autres = releve ? inconnus(releve) : [];
    return (
        <VStack gap={8}>
            <VStack gap={4}>
                <HStack gap={2} wrap="wrap">
                    <Button
                        label="Lire les compteurs"
                        variant="primary"
                        isLoading={envoi || machine.file.total > 0}
                        isDisabled={bloque || !releve}
                        onClick={() => releve && void demander({ ranges: releve.ranges.known, sync: true })}
                    />
                    <Button
                        label="Tout balayer"
                        variant="secondary"
                        isDisabled={bloque || !releve}
                        onClick={() => releve && void demander({ ranges: releve.ranges.all, sync: true })}
                    />
                </HStack>
                <Text color="secondary">
                    Le balayage ramène aussi les compteurs dont le sens est inconnu. Une lecture ne change rien sur la
                    machine.
                </Text>
                {machine.probleme && (
                    <Banner status="warning" title="Lecture impossible" description={machine.probleme} />
                )}
                {(echec ?? erreur) && (
                    <Banner status="error" title="Compteurs indisponibles" description={echec ?? erreur} />
                )}
                {info && <Banner status="info" title={info} />}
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
                {!encours && attente.length > 0 && (
                    <Text color="secondary">Demande en attente : la machine viendra la chercher.</Text>
                )}
            </VStack>
            {!releve && !erreur && <ProgressBar label="Chargement des compteurs" value={0} isIndeterminate />}
            {releve?.count === 0 && (
                <EmptyState
                    title="Aucun compteur enregistré"
                    description="Les lire lance l'écoute de la machine, et ne change rien à ses réglages."
                />
            )}
            {releve && <Boissons stats={releve.stats} />}
            {releve && releve.known.length > 0 && (
                <Bloc
                    titre="Compteurs identifiés"
                    action={
                        <Copier
                            label="Copier les compteurs identifiés"
                            lignes={[
                                ['Compteur', 'Id', 'Valeur', 'Unité', 'Brut'],
                                ...releve.known.map((k) => [libelle(k.key), k.id, k.value, k.unit ?? '', k.raw]),
                            ]}
                        />
                    }
                >
                    <Table
                        data={releve.known as Ligne<Connu>[]}
                        columns={COLONNES_CONNUS}
                        idKey="id"
                        density="compact"
                    />
                </Bloc>
            )}
            {releve && <Nommes releve={releve} bloque={bloque} lire={(portee) => void demander({ named: portee })} />}
            {releve?.sync && (
                <Bloc
                    titre="Mesures des grains"
                    aide="Les paramètres 500 à 509, que le balayage ne ramène pas : seuls trois ont un sens établi."
                    action={
                        <Copier
                            label="Copier les mesures des grains"
                            lignes={[
                                ['Id', 'Sens', 'Valeur', 'Unité'],
                                ...releve.sync.words.map((m) => [
                                    m.id,
                                    m.key ? libelle(m.key) : '',
                                    m.value,
                                    m.unit ?? '',
                                ]),
                            ]}
                        />
                    }
                >
                    <Table
                        data={releve.sync.words as Ligne<Mot>[]}
                        columns={COLONNES_MOTS}
                        idKey="id"
                        density="compact"
                    />
                </Bloc>
            )}
            {autres.length > 0 && (
                <Bloc
                    titre="Compteurs non identifiés"
                    aide="Donnés bruts, sans étiquette inventée."
                    action={
                        <Copier
                            label="Copier les compteurs non identifiés"
                            lignes={[['Id', 'Valeur'], ...autres.map((c) => [c.id, c.valeur])]}
                        />
                    }
                >
                    <Collapsible trigger={`${autres.length} compteur(s)`} defaultIsOpen={false}>
                        <Table data={autres} columns={COLONNES_INCONNUS} idKey="id" density="compact" />
                    </Collapsible>
                </Bloc>
            )}
        </VStack>
    );
}

export default function Statistiques({ vue: initiale }: { vue: Vue }) {
    const { vue, branche } = useEtat(initiale);
    const [choisie, setChoisie] = useState(vue.machines[0]?.id);
    const machine = vue.machines.find((m) => m.id === choisie) ?? vue.machines[0];

    return (
        <Cadre
            titre="Statistiques"
            branche={branche}
            description="La machine compte par famille de boissons, jamais tasse par tasse."
        >
            {vue.machines.length > 1 && (
                <Selector
                    label="Machine"
                    options={vue.machines.map((m) => ({ value: m.id, label: nomMachine(m) }))}
                    value={machine?.id}
                    onChange={(id) => id && setChoisie(id)}
                />
            )}
            {machine ? <Machine key={machine.id} machine={machine} /> : <EmptyState title="Aucune machine" />}
        </Cadre>
    );
}
