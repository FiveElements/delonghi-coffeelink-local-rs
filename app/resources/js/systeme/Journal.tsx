import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { Selector } from '@astryxdesign/core/Selector';
import { pixel, proportional, Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { VStack } from '@astryxdesign/core/VStack';
import { useMemo, useState } from 'react';

import { appeler, journalCommun, type Ligne, type Vue } from '../etat';
import { filtrer, type Sens } from './donnees';

const SENS = { entrant: 'Reçu', sortant: 'Envoyé', systeme: 'Serveur' } as const;

const OPTIONS = [{ value: 'tous', label: 'Tous' }, ...Object.entries(SENS).map(([value, label]) => ({ value, label }))];

const COLONNES = [
    {
        key: 'at',
        header: 'Heure',
        width: pixel(88),
        renderCell: (l: Ligne) => <Timestamp value={l.at} format="system_time" hasTooltip={false} />,
    },
    { key: 'sens', header: 'Sens', width: pixel(80), renderCell: (l: Ligne) => SENS[l.sens] },
    { key: 'qui', header: 'Origine', width: pixel(112) },
    { key: 'sujet', header: 'Sujet', width: pixel(104) },
    {
        key: 'resume',
        header: 'Détail',
        width: proportional(1, { minWidth: 200 }),
        renderCell: (l: Ligne) => (l.repetitions > 1 ? `${l.resume} (×${l.repetitions})` : l.resume),
    },
];

export function Journal({ vue }: { vue: Vue }) {
    const lignes = useMemo(() => journalCommun(vue), [vue]);
    const [sens, setSens] = useState<Sens>('tous');
    const [recherche, setRecherche] = useState('');
    const [confirme, setConfirme] = useState(false);
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);
    const vues = filtrer(lignes, sens, recherche);

    async function vider() {
        setEnvoi(true);
        setEchec(null);
        try {
            await appeler('journal?source=machine', vue.machines[0]?.id ?? '', { method: 'DELETE' });
        } catch (e) {
            setEchec((e as Error).message);
        } finally {
            setEnvoi(false);
            setConfirme(false);
        }
    }

    return (
        <VStack gap={4}>
            <HStack gap={3} justify="between" vAlign="center" wrap="wrap">
                <Heading level={2}>Journal</Heading>
                <Button
                    label="Vider le journal"
                    variant="ghost"
                    isDisabled={!lignes.length}
                    onClick={() => setConfirme(true)}
                />
            </HStack>
            {echec && <Banner status="error" title="Journal non vidé" description={echec} />}
            <HStack gap={3} vAlign="end" wrap="wrap">
                <Selector label="Sens" options={OPTIONS} value={sens} onChange={(v) => v && setSens(v as Sens)} />
                <TextInput
                    type="search"
                    label="Rechercher"
                    placeholder="Sujet ou détail"
                    value={recherche}
                    onChange={setRecherche}
                    hasClear
                />
                <Text color="secondary" role="status">
                    {vues.length === lignes.length
                        ? `${lignes.length} ligne(s)`
                        : `${vues.length} sur ${lignes.length}`}
                </Text>
            </HStack>
            {vues.length ? (
                <Table data={vues} columns={COLONNES} idKey="id" density="compact" />
            ) : (
                <EmptyState isCompact title={lignes.length ? 'Aucune ligne ne correspond' : 'Journal vide'} />
            )}
            {confirme && (
                <AlertDialog
                    isOpen
                    onOpenChange={(ouvert) => !ouvert && setConfirme(false)}
                    title="Vider le journal ?"
                    description={`${lignes.length} ligne(s) seront effacées du serveur, pour tous les écrans ouverts. Rien n'est envoyé à la machine.`}
                    cancelLabel="Annuler"
                    actionLabel="Vider"
                    isActionLoading={envoi}
                    onAction={() => void vider()}
                />
            )}
        </VStack>
    );
}
