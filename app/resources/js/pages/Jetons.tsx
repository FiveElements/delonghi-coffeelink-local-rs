import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { CheckboxList, CheckboxListItem } from '@astryxdesign/core/CheckboxList';
import { CodeBlock } from '@astryxdesign/core/CodeBlock';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { pixel, proportional, Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { Token } from '@astryxdesign/core/Token';
import { VStack } from '@astryxdesign/core/VStack';
import { useCallback, useEffect, useState } from 'react';

import { Cadre } from '../Cadre';
import { appeler, useEtat, raison, type Vue } from '../etat';
import {
    choisirNatures,
    commandeClaude,
    libelleCategorie,
    libellePortees,
    type Jeton,
    type JetonCree,
    type Jetons,
} from '../jetons';

const NATURES: Record<string, { label: string; description: string }> = {
    lecture: { label: 'Lecture', description: 'Consulter, sans rien déclencher' },
    action: { label: 'Action', description: 'Agir sur la machine ou écrire' },
};

const NOM_MAX = 60;

function Creation({ jetons, onCree }: { jetons: Jetons; onCree: (jeton: JetonCree) => void }) {
    const [nom, setNom] = useState('');
    const [portees, setPortees] = useState<string[]>([]);
    /** Un champ vierge n'est pas une faute tant qu'on n'a pas essayé de créer. */
    const [essaye, setEssaye] = useState(false);
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);
    const probleme = !nom.trim()
        ? 'Donnez un nom au jeton.'
        : nom.trim().length > NOM_MAX
          ? `${NOM_MAX} caractères au maximum.`
          : null;

    async function creer() {
        setEssaye(true);
        if (probleme || envoi) return;
        setEnvoi(true);
        setEchec(null);
        try {
            const corps = { name: nom.trim(), scopes: portees };
            onCree(await appeler<JetonCree>('mcp-tokens', null, { method: 'POST', corps }));
            setNom('');
            setPortees([]);
            setEssaye(false);
        } catch (e) {
            setEchec(raison(e));
        } finally {
            setEnvoi(false);
        }
    }

    return (
        <VStack gap={4}>
            <Heading level={2}>Créer un jeton</Heading>
            {echec && <Banner status="error" title="Jeton non créé" description={echec} />}
            <TextInput
                label="Nom du jeton"
                placeholder="Assistant de cuisine"
                value={nom}
                onChange={setNom}
                onEnter={() => void creer()}
                status={essaye && probleme ? { type: 'error', message: probleme } : undefined}
            />
            <VStack gap={1}>
                <Heading level={3}>Portées</Heading>
                <Text color="secondary">Rien n'est coché d'avance : un jeton sans portée n'ouvre aucun outil.</Text>
            </VStack>
            <Grid columns={{ minWidth: 240, max: 4 }} gap={4}>
                {jetons.categories.map((categorie) => (
                    <CheckboxList
                        key={categorie}
                        label={libelleCategorie(categorie)}
                        density="compact"
                        value={portees
                            .filter((p) => p.startsWith(`${categorie}:`))
                            .map((p) => p.slice(categorie.length + 1))}
                        onChange={(natures) => setPortees((p) => choisirNatures(p, categorie, natures))}
                    >
                        {(jetons.naturesParCategorie[categorie] ?? []).map((nature) => (
                            <CheckboxListItem
                                key={nature}
                                value={nature}
                                label={NATURES[nature]?.label ?? nature}
                                description={NATURES[nature]?.description}
                            />
                        ))}
                    </CheckboxList>
                ))}
            </Grid>
            <HStack>
                <Button label="Créer le jeton" variant="primary" isLoading={envoi} onClick={() => void creer()} />
            </HStack>
        </VStack>
    );
}

function JetonNeuf({ jeton, onFermer }: { jeton: JetonCree; onFermer: () => void }) {
    return (
        <Banner
            status="success"
            title={`Jeton « ${jeton.name} » créé`}
            description="Copiez-le maintenant : il ne sera plus jamais affiché, même sur cette page."
            collapsible={false}
        >
            <VStack gap={4}>
                <CodeBlock title="Jeton" code={jeton.token} hasLanguageLabel={false} isWrapped width="100%" />
                <CodeBlock
                    title="Brancher Claude Code"
                    code={commandeClaude(location.origin, jeton.token)}
                    hasLanguageLabel={false}
                    isWrapped
                    width="100%"
                />
                <HStack>
                    <Button label="J'ai copié le jeton" onClick={onFermer} />
                </HStack>
            </VStack>
        </Banner>
    );
}

function Existants({ jetons, onRevoquer }: { jetons: Jeton[]; onRevoquer: (jeton: Jeton) => void }) {
    if (!jetons.length) {
        return (
            <EmptyState
                isCompact
                title="Aucun jeton"
                description="Sans jeton valide, le point d'accès MCP refuse tout le monde."
            />
        );
    }
    const colonnes = [
        {
            key: 'name',
            header: 'Nom',
            width: proportional(1, { minWidth: 140 }),
            renderCell: (j: Jeton) => (
                <HStack gap={2} vAlign="center" wrap="wrap">
                    <Text color={j.revokedAt ? 'secondary' : 'primary'}>{j.name}</Text>
                    {j.revokedAt && <Token label="Révoqué" />}
                </HStack>
            ),
        },
        {
            key: 'scopes',
            header: 'Portées',
            width: proportional(2, { minWidth: 200 }),
            renderCell: (j: Jeton) => libellePortees(j.scopes),
        },
        {
            key: 'createdAt',
            header: 'Créé',
            width: pixel(112),
            renderCell: (j: Jeton) => <Timestamp value={new Date(j.createdAt).toISOString()} format="system_date" />,
        },
        {
            key: 'lastUsedAt',
            header: 'Dernier usage',
            width: pixel(144),
            renderCell: (j: Jeton) =>
                j.lastUsedAt ? (
                    <Timestamp value={new Date(j.lastUsedAt).toISOString()} format="relative" isLive />
                ) : (
                    'Jamais'
                ),
        },
        {
            key: 'action',
            header: 'Action',
            width: pixel(144),
            renderCell: (j: Jeton) =>
                !j.revokedAt && (
                    <Button
                        label="Révoquer"
                        aria-label={`Révoquer ${j.name}`}
                        size="sm"
                        variant="destructive"
                        onClick={() => onRevoquer(j)}
                    />
                ),
        },
    ];
    return <Table data={jetons} columns={colonnes} idKey="id" />;
}

export default function PageJetons({ vue: initiale }: { vue: Vue }) {
    const { vue, branche } = useEtat(initiale);
    const [jetons, setJetons] = useState<Jetons | null>(null);
    const [echec, setEchec] = useState<string | null>(null);
    const [neuf, setNeuf] = useState<JetonCree | null>(null);
    const [aRevoquer, setARevoquer] = useState<Jeton | null>(null);
    const [envoi, setEnvoi] = useState(false);

    const relire = useCallback(async () => {
        try {
            setJetons(await appeler<Jetons>('mcp-tokens', null));
            setEchec(null);
        } catch (e) {
            setEchec(raison(e));
        }
    }, []);
    // oxlint-disable-next-line react/set-state-in-effect -- `relire` n'écrit l'état qu'après la réponse
    useEffect(() => void relire(), [relire]);

    async function revoquer(jeton: Jeton) {
        setEnvoi(true);
        let refus: string | null = null;
        try {
            await appeler(`mcp-tokens/${jeton.id}`, null, { method: 'DELETE' });
        } catch (e) {
            refus = raison(e);
        }
        await relire();
        if (refus) setEchec(refus);
        setEnvoi(false);
        setARevoquer(null);
    }

    return (
        <Cadre
            titre="Accès MCP"
            branche={branche}
            description="Un jeton donne à un assistant (client MCP) l'accès qu'il porte, sur toutes les machines de ce serveur."
        >
            {!vue.commandes && (
                <Banner
                    status="info"
                    title="Lecture seule"
                    description="COFFEELINK_COMMANDES est désactivé : même avec une portée d'action, un assistant ne peut rien déclencher sur la machine."
                />
            )}
            {echec && <Banner status="error" title="Une demande a échoué" description={echec} />}
            {jetons && (
                <Creation
                    jetons={jetons}
                    onCree={(jeton) => {
                        setNeuf(jeton);
                        void relire();
                    }}
                />
            )}
            {neuf && <JetonNeuf jeton={neuf} onFermer={() => setNeuf(null)} />}
            {jetons && (
                <VStack gap={4}>
                    <Heading level={2}>Jetons existants</Heading>
                    <Existants jetons={jetons.tokens} onRevoquer={setARevoquer} />
                </VStack>
            )}
            {aRevoquer && (
                <AlertDialog
                    isOpen
                    onOpenChange={(ouvert) => !ouvert && setARevoquer(null)}
                    title={`Révoquer le jeton « ${aRevoquer.name} » ?`}
                    description="Toute connexion MCP qui l'utilise sera refusée dès sa prochaine demande. C'est définitif."
                    cancelLabel="Annuler"
                    actionLabel="Révoquer"
                    actionVariant="destructive"
                    isActionLoading={envoi}
                    onAction={() => void revoquer(aRevoquer)}
                />
            )}
        </Cadre>
    );
}
