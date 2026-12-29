import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { List, ListItem } from '@astryxdesign/core/List';
import { Selector } from '@astryxdesign/core/Selector';
import { Skeleton } from '@astryxdesign/core/Skeleton';
import { Text } from '@astryxdesign/core/Text';
import { Token } from '@astryxdesign/core/Token';
import { VStack } from '@astryxdesign/core/VStack';
import { ArrowDownToLine, ListOrdered, Pencil, RefreshCw } from 'lucide-react';
import { useState } from 'react';

import { useActions, type Actions } from '../actions';
import { bornes, resumer, useLecture, type Boisson, type Catalogue, type Reglage } from '../boissons';
import { Editeur } from '../boissons/Editeur';
import { Confirmer } from '../Confirmer';
import type { Vue, VueMachine } from '../etat';
import { Avancement, ParMachine } from '../ParMachine';
import {
    favorites,
    nomEmplacement,
    nomFavorite,
    nomProfil,
    refusOrdre,
    type Emplacement,
    type Profil,
    type RecettesTransferables,
    type TousProfils,
} from '../profils';
import { Nommage, type Nomme } from '../profils/Nommage';
import { Ordre } from '../profils/Ordre';
import { Transfert } from '../profils/Transfert';
import { Refus } from '../Refus';

const PERSISTANT = "L'écriture reste dans la machine. Elle est relue ensuite : ce qui s'affiche alors vient d'elle.";
const SANS_DESSIN =
    "Le dessin actuel est inconnu et serait remplacé : lire d'abord les noms. Certains emplacements ne le donnent jamais.";

const COLONNES = { minWidth: 320, max: 3 };

/** Le temps de lire la base : des fiches de la hauteur ordinaire. */
const ATTENTE = [0, 1, 2, 3, 4];
const HAUTEUR_FICHE = 168;

const LECTURES = [
    { value: 'all', label: 'Tout' },
    { value: 'names', label: 'Noms des profils' },
    { value: 'customNames', label: 'Noms des recettes de la machine' },
    { value: 'order', label: 'Ordre des boissons' },
];

type Fenetre =
    | { genre: 'nom'; cible: Nomme }
    | { genre: 'ordre'; profil: Profil }
    | { genre: 'transfert'; emplacement: Emplacement };

interface PropsBoisson {
    machine: VueMachine;
    profils: Profil[];
    interdit: string | null;
    actions: Actions;
}

/** Remplace les réglages qu'une boisson garde dans un profil. */
function ReglagesDeBoisson({ machine, profils, interdit, actions }: PropsBoisson) {
    const [numero, setNumero] = useState(profils[0]?.id ?? 1);
    const [edition, setEdition] = useState<Boisson | null>(null);
    const catalogue = useLecture<Catalogue>(`beverages?profile=${numero}`, machine.id, machine.enregistrements);
    const profil = profils.find((p) => p.id === numero) ?? { id: numero, name: null };
    const reglables = catalogue.donnees?.beverages.filter((b) => bornes(b).length) ?? [];

    function editer(boisson: Boisson | null) {
        actions.oublierRefus();
        setEdition(boisson);
    }

    function ecrire(boisson: Boisson, params: Reglage[]) {
        const connus = boisson.values?.params.flatMap((p) => (p.value === undefined ? [] : [{ ...p, value: p.value }]));
        const avant = connus?.length ? `Actuellement : ${resumer(boisson, connus)}.` : 'Réglages actuels non lus.';
        actions.demander({
            titre: `Enregistrer « ${boisson.label} » pour ${nomProfil(profil)} ?`,
            description: `${avant} Nouveaux réglages : ${resumer(boisson, params)}. ${PERSISTANT}`,
            action: 'Enregistrer',
            confirmer: async () => {
                await actions.poster('command', {
                    action: 'saveToProfile',
                    beverageId: boisson.id,
                    profileId: numero,
                    params,
                });
                setEdition(null);
            },
        });
    }

    return (
        <VStack gap={4}>
            <VStack gap={1}>
                <Heading level={2}>Réglages enregistrés d'une boisson</Heading>
                <Text color="secondary">Ce que la machine sert quand ce profil choisit cette boisson.</Text>
            </VStack>
            {catalogue.erreur && (
                <Banner status="error" title="Boissons indisponibles" description={catalogue.erreur} />
            )}
            <Grid columns={{ minWidth: 240, max: 2 }} gap={3}>
                <Selector
                    label="Profil"
                    options={profils.map((p) => ({ value: String(p.id), label: nomProfil(p) }))}
                    value={String(numero)}
                    onChange={(id) => id && setNumero(Number(id))}
                    width="100%"
                />
                <Selector
                    label="Boisson"
                    placeholder={reglables.length ? 'Choisir une boisson…' : 'Boissons à lire sur la page Boissons'}
                    isDisabled={!reglables.length}
                    options={reglables.map((b) => ({ value: String(b.id), label: b.label }))}
                    value={undefined}
                    onChange={(id) => editer(reglables.find((b) => String(b.id) === id) ?? null)}
                    width="100%"
                />
            </Grid>
            {edition && (
                <Editeur
                    key={`${numero}-${edition.id}`}
                    boisson={edition}
                    profil={nomProfil(profil)}
                    blocage={interdit}
                    refus={actions.echec}
                    onFermer={() => editer(null)}
                    onEcrire={(params) => ecrire(edition, params)}
                />
            )}
        </VStack>
    );
}

function Machine({ machine, interdit }: { machine: VueMachine; interdit: string | null }) {
    const actions = useActions(machine.id);
    const { agir, demander, poster, echec, oublierRefus } = actions;
    const [quoi, setQuoi] = useState('all');
    const [fenetre, setFenetre] = useState<Fenetre | null>(null);
    const profils = useLecture<TousProfils>('profiles', machine.id, machine.enregistrements);
    const recettes = useLecture<RecettesTransferables>('recipes', machine.id, machine.enregistrements);
    const donnees = profils.donnees;
    const nommable = donnees?.model.namesCustomizable !== false;
    /** Une fenêtre ne se ferme qu'après l'accord du serveur : un refus s'y lit, la saisie intacte. */
    const fermer = () => setFenetre(null);
    function ouvrir(f: Fenetre | null) {
        oublierRefus();
        setFenetre(f);
    }

    function activer(p: Profil) {
        demander({
            titre: `Activer « ${nomProfil(p)} » ?`,
            description: 'La machine passe sur ce profil. Aucune boisson ne coule.',
            action: 'Activer',
            confirmer: () => poster('command', { action: 'selectProfile', profileId: p.id }),
        });
    }

    function renommer({ kind, index, quoi: objet, nom: ancien }: Nomme, name: string, icon: number) {
        demander({
            titre: `Renommer « ${ancien || objet} » en « ${name} » ?`,
            description: PERSISTANT,
            action: 'Renommer',
            confirmer: async () => {
                await poster('profiles/name', { kind, index, name, icon });
                fermer();
            },
        });
    }

    function ordonner(p: Profil, beverageIds: number[]) {
        demander({
            titre: `Changer l'ordre des boissons de « ${nomProfil(p)} » ?`,
            description: PERSISTANT,
            action: "Écrire l'ordre",
            confirmer: async () => {
                await poster('profiles/favorites', { profileId: p.id, beverageIds });
                fermer();
            },
        });
    }

    function transferer(e: Emplacement, { recipe }: RecettesTransferables['recipes'][number], perdus: string[]) {
        const profil = donnees?.profiles.find((p) => p.id === recipe.profileId);
        const perte = perdus.length ? ` Réglages perdus : ${perdus.join(', ')}.` : '';
        demander({
            titre: `Remplacer « ${nomEmplacement(e)} » par « ${recipe.name} » ?`,
            description: `Le nom et le dessin de l'emplacement ${e.slot} sont remplacés, et ses réglages pour ${profil ? nomProfil(profil) : `le profil ${recipe.profileId}`}.${perte} ${PERSISTANT}`,
            action: 'Remplacer',
            confirmer: async () => {
                const { id: recipeId, updatedAt: recipeUpdatedAt } = recipe;
                try {
                    await poster('command', { action: 'transferToSlot', recipeId, recipeUpdatedAt, slot: e.slot });
                } catch (refus) {
                    // Elle a pu changer sur un autre écran : montrer celle qui partirait maintenant.
                    recettes.relire();
                    throw refus;
                }
                fermer();
            },
        });
    }

    const refusNommage = (icone: number | null) => interdit ?? (icone === null ? SANS_DESSIN : null);

    return (
        <VStack gap={6}>
            {!fenetre && <Refus raison={echec} />}
            {(profils.erreur ?? recettes.erreur) && (
                <Banner status="error" title="Lecture impossible" description={profils.erreur ?? recettes.erreur} />
            )}
            <HStack gap={4} justify="between" vAlign="end" wrap="wrap">
                <Heading level={2}>Dans la machine</Heading>
                <HStack gap={3} vAlign="end" wrap="wrap">
                    <Selector label="À lire" options={LECTURES} value={quoi} onChange={(v) => v && setQuoi(v)} />
                    <Button
                        label="Lire sur la machine"
                        icon={<Icon icon={RefreshCw} />}
                        tooltip={machine.probleme ?? undefined}
                        isLoading={machine.file.encours?.rang === 2}
                        isDisabled={machine.probleme !== null}
                        onClick={() => void agir(() => poster('profiles/import', { what: quoi }))}
                    />
                </HStack>
            </HStack>
            <Avancement machine={machine} />
            {!donnees && !profils.erreur && (
                <Grid columns={COLONNES} gap={4} role="status" aria-label="Chargement des profils">
                    {ATTENTE.map((i) => (
                        <Skeleton key={i} index={i} height={HAUTEUR_FICHE} radius={4} />
                    ))}
                </Grid>
            )}
            {donnees && (
                <>
                    <Grid columns={COLONNES} gap={4}>
                        {donnees.profiles.map((p) => {
                            const ordre = favorites(p);
                            const refus = refusNommage(p.icon);
                            const sansOrdre = refusOrdre(p);
                            return (
                                <Card key={p.id}>
                                    <VStack gap={3}>
                                        <HStack gap={2} vAlign="center" justify="between">
                                            <Heading level={3}>{nomProfil(p)}</Heading>
                                            {donnees.active?.id === p.id && <Token label="Actif" color="green" />}
                                        </HStack>
                                        {p.name !== `Profil ${p.id}` && (
                                            <Text type="supporting">
                                                {p.name === null ? 'Nom non lu' : `Profil ${p.id}`}
                                            </Text>
                                        )}
                                        <Text>
                                            {ordre.length
                                                ? ordre.map(nomFavorite).join(', ')
                                                : 'Ordre des boissons non lu'}
                                        </Text>
                                        <HStack gap={2} wrap="wrap">
                                            <Button
                                                label={`Activer ${nomProfil(p)}`}
                                                isDisabled={interdit !== null}
                                                tooltip={interdit ?? undefined}
                                                onClick={() => activer(p)}
                                            >
                                                Activer
                                            </Button>
                                            {nommable && (
                                                <Button
                                                    label={`Renommer ${nomProfil(p)}`}
                                                    icon={<Icon icon={Pencil} />}
                                                    variant="ghost"
                                                    isDisabled={refus !== null}
                                                    tooltip={refus ?? undefined}
                                                    onClick={() =>
                                                        ouvrir({
                                                            genre: 'nom',
                                                            cible: {
                                                                kind: 'profile',
                                                                index: p.id,
                                                                quoi: `Profil ${p.id}`,
                                                                nom: p.name ?? '',
                                                                icone: p.icon ?? 0,
                                                            },
                                                        })
                                                    }
                                                >
                                                    Renommer
                                                </Button>
                                            )}
                                            <Button
                                                label={`Ordre des boissons de ${nomProfil(p)}`}
                                                icon={<Icon icon={ListOrdered} />}
                                                variant="ghost"
                                                isDisabled={interdit !== null || sansOrdre !== null}
                                                tooltip={interdit ?? sansOrdre ?? undefined}
                                                onClick={() => ouvrir({ genre: 'ordre', profil: p })}
                                            >
                                                Ordre
                                            </Button>
                                        </HStack>
                                    </VStack>
                                </Card>
                            );
                        })}
                    </Grid>
                    <Text type="supporting">
                        « Actif » désigne le dernier profil choisi depuis ce serveur : la machine ne dit pas lequel elle
                        utilise.
                    </Text>
                    {donnees.customs.length > 0 && (
                        <VStack gap={4}>
                            <VStack gap={1}>
                                <Heading level={2}>Recettes de la machine</Heading>
                                <Text color="secondary">
                                    Ses emplacements personnels. Un nom ne prouve pas que l'emplacement est configuré.
                                </Text>
                            </VStack>
                            <List hasDividers edge="flush">
                                {donnees.customs.map((e) => {
                                    const refus = refusNommage(e.icon);
                                    return (
                                        <ListItem
                                            key={e.slot}
                                            label={nomEmplacement(e)}
                                            description={
                                                <VStack gap={2}>
                                                    <Text type="supporting">
                                                        {e.name === null ? 'Nom non lu' : `Emplacement ${e.slot}`}
                                                    </Text>
                                                    <HStack gap={2} wrap="wrap">
                                                        {nommable && (
                                                            <Button
                                                                label={`Renommer ${nomEmplacement(e)}`}
                                                                variant="ghost"
                                                                icon={<Icon icon={Pencil} />}
                                                                size="sm"
                                                                isDisabled={refus !== null}
                                                                tooltip={refus ?? undefined}
                                                                onClick={() =>
                                                                    ouvrir({
                                                                        genre: 'nom',
                                                                        cible: {
                                                                            kind: 'custom',
                                                                            index: e.slot,
                                                                            quoi: `Emplacement ${e.slot}`,
                                                                            nom: e.name ?? '',
                                                                            icone: e.icon ?? 0,
                                                                        },
                                                                    })
                                                                }
                                                            >
                                                                Renommer
                                                            </Button>
                                                        )}
                                                        <Button
                                                            label={`Transférer une recette vers ${nomEmplacement(e)}`}
                                                            icon={<Icon icon={ArrowDownToLine} />}
                                                            size="sm"
                                                            isDisabled={interdit !== null || !recettes.donnees}
                                                            tooltip={interdit ?? undefined}
                                                            onClick={() =>
                                                                ouvrir({ genre: 'transfert', emplacement: e })
                                                            }
                                                        >
                                                            Transférer une recette
                                                        </Button>
                                                    </HStack>
                                                </VStack>
                                            }
                                        />
                                    );
                                })}
                            </List>
                        </VStack>
                    )}
                    <ReglagesDeBoisson
                        machine={machine}
                        profils={donnees.profiles}
                        interdit={interdit}
                        actions={actions}
                    />
                </>
            )}
            {fenetre?.genre === 'nom' && (
                <Nommage
                    cible={fenetre.cible}
                    interdit={interdit}
                    erreur={echec}
                    onFermer={() => ouvrir(null)}
                    onEcrire={(nom, icone) => renommer(fenetre.cible, nom, icone)}
                />
            )}
            {fenetre?.genre === 'ordre' && (
                <Ordre
                    profil={fenetre.profil}
                    interdit={interdit}
                    erreur={echec}
                    onFermer={() => ouvrir(null)}
                    onEcrire={(ids) => ordonner(fenetre.profil, ids)}
                />
            )}
            {fenetre?.genre === 'transfert' && (
                <Transfert
                    emplacement={fenetre.emplacement}
                    recettes={recettes.donnees?.recipes ?? []}
                    interdit={interdit}
                    erreur={echec}
                    onFermer={() => ouvrir(null)}
                    onTransferer={(recette, perdus) => transferer(fenetre.emplacement, recette, perdus)}
                />
            )}
            <Confirmer {...actions} />
        </VStack>
    );
}

export default function Profils({ vue }: { vue: Vue }) {
    return (
        <ParMachine
            titre="Profils"
            description="Les noms, l'ordre des boissons et les recettes gardés dans la machine."
            vue={vue}
        >
            {(machine, interdit) => <Machine key={machine.id} machine={machine} interdit={interdit} />}
        </ParMachine>
    );
}
