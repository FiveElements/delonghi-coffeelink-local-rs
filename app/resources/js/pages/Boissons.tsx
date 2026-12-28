import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { Selector } from '@astryxdesign/core/Selector';
import { Skeleton } from '@astryxdesign/core/Skeleton';
import { Tab, TabList } from '@astryxdesign/core/TabList';
import { VStack } from '@astryxdesign/core/VStack';
import { Coffee, RefreshCw, SlidersHorizontal, Trash2 } from 'lucide-react';
import { memo, useMemo, useRef, useState, type CSSProperties } from 'react';

import {
    bornes,
    contenance,
    profilsProposes,
    rayons,
    reglagesDirects,
    resumer,
    suivre,
    useLecture,
    type Boisson,
    type Catalogue,
    type Profils,
    type Recette,
    type Recettes,
    type Reglage,
} from '../boissons';
import { Carte } from '../boissons/Carte';
import { Editeur } from '../boissons/Editeur';
import { Suivi } from '../boissons/Suivi';
import { Cadre } from '../Cadre';
import { ChoixMachine } from '../ChoixMachine';
import { confirmationRequise, type Geste } from '../confirmations';
import { appeler, useEtat, useMaintenant, type Vue, type VueMachine } from '../etat';
import { useMachineChoisie } from '../machine';

/** Le suivi et son arrêt restent sous les yeux quand on parcourt les boissons. */
const EN_VUE: CSSProperties = {
    position: 'sticky',
    insetBlockStart: 0,
    zIndex: 1,
    // Déborde un peu : rien de ce qui défile ne dépasse sur les côtés.
    marginInline: 'calc(var(--spacing-1) * -1)',
    background: 'var(--color-background-surface)',
};

/** Deux cartes de front sur un téléphone, cinq au plus : le dessin doit rester grand. */
const COLONNES = { minWidth: 148, max: 5 };

/** La hauteur ordinaire d'une carte : le chargement ne fait pas sauter la page. */
const HAUTEUR_CARTE = 300;

/** De quoi remplir l'écran pendant le chargement. */
const ATTENTE = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

/** Le temps que l'état poussé par le serveur désactive les boutons (ms). */
const ANTI_REBOND = 1500;

const AVERTISSEMENT = "Vérifier qu'une tasse est en place : la boisson coule dès que la machine reçoit la commande.";

interface Demande {
    titre: string;
    description: string;
    action: string;
    danger?: boolean;
    confirmer: () => Promise<unknown>;
}

interface Edition {
    boisson: Boisson;
    recette: Recette['recipe'] | null;
}

interface PropsRayons {
    catalogue: Catalogue;
    blocage: string | null;
    onPreparer: (b: Boisson) => void;
    onRegler: (e: Edition) => void;
}

/** Mémoïsé : l'état de la machine arrive plusieurs fois par seconde, le catalogue presque jamais. */
const LesBoissons = memo(function LesBoissons({ catalogue, blocage, onPreparer, onRegler }: PropsRayons) {
    return rayons(catalogue).map((rayon) => (
        <VStack gap={4} key={rayon.titre}>
            <Heading level={2}>{rayon.titre}</Heading>
            <Grid columns={COLONNES} gap={3}>
                {rayon.boissons.map((b) => (
                    <Carte
                        key={b.id}
                        nom={b.label}
                        detail={
                            b.beanSystem?.name ? `Grain : ${b.beanSystem.name}` : contenance(b) || 'Réglages non lus'
                        }
                        id={b.id}
                        icone={b.icon}
                        blocage={blocage}
                        onPreparer={() => onPreparer(b)}
                    >
                        <Button
                            label={`Régler ${b.label}`}
                            variant="ghost"
                            icon={<Icon icon={SlidersHorizontal} />}
                            width="100%"
                            onClick={() => onRegler({ boisson: b, recette: null })}
                        >
                            Régler
                        </Button>
                    </Carte>
                ))}
            </Grid>
        </VStack>
    ));
});

interface PropsRecettes {
    recettes: Recette[];
    catalogue: Catalogue;
    blocage: string | null;
    onPreparer: (r: Recette) => void;
    onModifier: (e: Edition) => void;
    onSupprimer: (r: Recette) => void;
}

const MesRecettes = memo(function MesRecettes(props: PropsRecettes) {
    const { recettes, catalogue, blocage, onPreparer, onModifier, onSupprimer } = props;
    const reglables = catalogue.beverages.filter((b) => bornes(b).length);
    return (
        <VStack gap={4}>
            <Selector
                label="Nouvelle recette à partir de"
                placeholder={reglables.length ? 'Choisir une boisson…' : 'Lire d’abord les boissons sur la machine'}
                isDisabled={!reglables.length}
                options={reglables.map((b) => ({ value: String(b.id), label: b.label }))}
                value={undefined}
                onChange={(id) => {
                    const boisson = reglables.find((b) => String(b.id) === id);
                    if (boisson) onModifier({ boisson, recette: null });
                }}
                width="100%"
            />
            {recettes.length === 0 && (
                <EmptyState
                    icon={<Icon icon={Coffee} size="lg" />}
                    title="Aucune recette"
                    description="Partir d'une boisson, ajuster ses réglages, puis lui donner un nom."
                />
            )}
            <Grid columns={COLONNES} gap={3}>
                {recettes.map((r) => (
                    <Carte
                        key={r.recipe.id}
                        nom={r.recipe.name || 'Sans nom'}
                        detail={
                            r.beverage
                                ? `${r.beverage.label} · ${resumer(r.beverage, r.recipe.params)}`
                                : `${r.recipe.apercu?.label ?? 'Boisson'} : inconnue de ce modèle`
                        }
                        id={r.recipe.beverageId}
                        icone={r.recipe.icon}
                        blocage={r.beverage ? blocage : 'Cette machine ne sait pas préparer cette boisson.'}
                        onPreparer={() => onPreparer(r)}
                    >
                        <Button
                            label={`Modifier ${r.recipe.name}`}
                            variant="ghost"
                            icon={<Icon icon={SlidersHorizontal} />}
                            width="100%"
                            isDisabled={!r.beverage}
                            onClick={() => r.beverage && onModifier({ boisson: r.beverage, recette: r.recipe })}
                        >
                            Modifier
                        </Button>
                        <Button
                            label={`Supprimer ${r.recipe.name}`}
                            variant="ghost"
                            icon={<Icon icon={Trash2} />}
                            width="100%"
                            onClick={() => onSupprimer(r)}
                        >
                            Supprimer
                        </Button>
                    </Carte>
                ))}
            </Grid>
        </VStack>
    );
});

function Machine({ machine, commandes }: { machine: VueMachine; commandes: boolean }) {
    const maintenant = useMaintenant();
    const profils = useLecture<Profils>('profiles', machine.id, machine.enregistrements);
    const [choisi, setChoisi] = useState<number | null>(null);
    const proposes = useMemo(() => (profils.donnees ? profilsProposes(profils.donnees) : []), [profils.donnees]);
    const actif = choisi ?? profils.donnees?.active?.id;
    const profil = proposes.find((p) => p.id === actif) ?? proposes[0] ?? { id: 1, nom: 'Profil 1' };
    const catalogue = useLecture<Catalogue>(`beverages?profile=${profil.id}`, machine.id, machine.enregistrements);
    const recettes = useLecture<Recettes>('recipes', machine.id, machine.enregistrements);

    const [onglet, setOnglet] = useState('boissons');
    const [edition, setEdition] = useState<Edition | null>(null);
    const [demande, setDemande] = useState<Demande | null>(null);
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);
    const envoiDirect = useRef(false);

    const [coulait, setCoulait] = useState<string | null>(null);
    const suivi = suivre(machine, maintenant, coulait);
    if (suivi.coule !== coulait) setCoulait(suivi.coule);
    const interdit = commandes
        ? machine.probleme
        : 'Lecture seule : ce serveur refuse les commandes (COFFEELINK_COMMANDES).';
    const blocage = interdit ?? (suivi.enCours ? 'Une préparation est déjà en cours.' : null);
    const lecture = machine.file.encours?.rang === 2 ? machine.file.encours : null;
    const boissonSuivie = catalogue.donnees?.beverages.find((b) => b.id === suivi.boisson);

    /** Un refus s'affiche sur la page ; rend vrai si la demande est acceptée. */
    async function agir(action: () => Promise<unknown>) {
        setEnvoi(true);
        setEchec(null);
        try {
            await action();
            return true;
        } catch (e) {
            setEchec((e as Error).message);
            return false;
        } finally {
            setEnvoi(false);
        }
    }
    const poster = (chemin: string, corps: object = {}) => appeler(chemin, machine.id, { method: 'POST', corps });

    /** La lecture complète porte sur le profil actif : les valeurs du profil affiché se demandent en plus. */
    async function toutLire() {
        await poster('readall');
        if (profil.id !== (profils.donnees?.active?.id ?? 1)) {
            await poster('beverages/import', { profileId: profil.id, what: 'values' });
        }
    }

    /** La question peut avoir été retirée pour ce geste, dans ce navigateur. */
    function demanderSauf(geste: Geste, d: Demande) {
        if (confirmationRequise(geste)) {
            setDemande(d);
            return;
        }
        // Sans la question, un double appui lancerait deux boissons.
        if (envoiDirect.current) return;
        envoiDirect.current = true;
        void confirmer(d).finally(() => setTimeout(() => (envoiDirect.current = false), ANTI_REBOND));
    }

    function demanderPreparation(nom: string, detail: string, corps: object) {
        demanderSauf('dispense', {
            titre: `Préparer « ${nom} » ?`,
            description: `${detail} ${AVERTISSEMENT}`,
            action: 'Préparer',
            confirmer: () => poster('command', { action: 'dispense', ...corps }),
        });
    }

    function preparer(b: Boisson, choisis?: Reglage[]) {
        const direct = reglagesDirects(b);
        const params = choisis ?? direct.reglages;
        const source = choisis ? "Réglages de l'éditeur." : direct.source;
        const resume = params.length ? `${resumer(b, params)}. ` : '';
        demanderPreparation(b.label, `${profil.nom}. ${resume}${source}`, {
            beverageId: b.id,
            profileId: edition?.recette?.profileId ?? profil.id,
            params,
        });
    }

    function preparerRecette({ recipe, beverage }: Recette) {
        if (!beverage) return;
        demanderPreparation(recipe.name, `${beverage.label}, ${resumer(beverage, recipe.params)}.`, {
            recipeId: recipe.id,
        });
    }

    function arreter() {
        setDemande({
            titre: 'Arrêter la préparation en cours ?',
            description:
                suivi.boisson === null
                    ? "Ce serveur n'a pas lancé cette préparation et ne sait pas laquelle c'est : l'arrêt part quand même."
                    : "La machine s'arrête dès qu'elle reçoit la commande.",
            action: 'Arrêter',
            danger: true,
            confirmer: () =>
                poster('command', { action: 'stop', beverageId: suivi.boisson ?? 1, profileId: profil.id }),
        });
    }

    function alimenter(allumer: boolean) {
        demanderSauf('power', {
            titre: allumer ? 'Allumer la machine ?' : 'Éteindre la machine ?',
            description: allumer
                ? "L'allumage déclenche un rinçage : de l'eau chaude coule par la buse."
                : 'La machine passe en veille, et peut rincer ses conduits avant de s’arrêter.',
            action: allumer ? 'Allumer' : 'Éteindre',
            confirmer: () => poster('command', { action: allumer ? 'on' : 'off' }),
        });
    }

    function supprimer({ recipe }: Recette) {
        setDemande({
            titre: `Supprimer « ${recipe.name} » ?`,
            description: "La recette est effacée de ce serveur. La machine n'est pas modifiée.",
            action: 'Supprimer',
            danger: true,
            confirmer: async () =>
                recettes.recevoir(
                    await appeler<Recettes>(`recipes?id=${encodeURIComponent(recipe.id)}`, machine.id, {
                        method: 'DELETE',
                    }),
                ),
        });
    }

    async function enregistrer({ boisson, recette }: Edition, name: string, params: Reglage[]) {
        recettes.recevoir(
            await appeler<Recettes>('recipes', machine.id, {
                method: 'POST',
                corps: {
                    id: recette?.id ?? `r-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
                    name,
                    beverageId: boisson.id,
                    profileId: recette?.profileId ?? profil.id,
                    params,
                    icon: recette?.icon ?? null,
                },
            }),
        );
        setEdition(null);
        setOnglet('recettes');
    }

    async function confirmer({ confirmer }: Demande) {
        const acceptee = await agir(confirmer);
        setDemande(null);
        if (acceptee) setEdition(null);
    }

    const erreurs = [echec, catalogue.erreur ?? profils.erreur ?? recettes.erreur].filter((e) => e !== null);
    const nomProfil = (id: number) => proposes.find((p) => p.id === id)?.nom ?? `Profil ${id}`;

    return (
        <VStack gap={6}>
            <VStack style={EN_VUE} paddingInline={1} paddingBlock={2}>
                <Suivi
                    machine={machine}
                    suivi={suivi}
                    maintenant={maintenant}
                    nom={boissonSuivie?.label ?? null}
                    interdit={interdit}
                    onArreter={arreter}
                    onAlimenter={alimenter}
                    onLireEtat={() => void agir(() => poster('ecoute'))}
                />
            </VStack>
            {machine.probleme && <Banner status="warning" title="Machine injoignable" description={machine.probleme} />}
            {erreurs.map((e) => (
                <Banner key={e} status="error" title="Demande refusée" description={e} />
            ))}
            {catalogue.donnees?.model.fallback && (
                <Banner
                    status="info"
                    title="Modèle inconnu"
                    description={`Les boissons montrées sont celles d'une ${catalogue.donnees.model.type}. « Lire sur la machine » demande son modèle.`}
                />
            )}
            <HStack gap={3} vAlign="end" wrap="wrap" justify="between">
                <VStack width={440} maxWidth="100%">
                    <Selector
                        label="Profil"
                        description="La machine le prend avec la prochaine préparation."
                        options={proposes.map((p) => ({ value: String(p.id), label: p.nom }))}
                        value={String(profil.id)}
                        onChange={(id) => id && setChoisi(Number(id))}
                        width="100%"
                    />
                </VStack>
                <Button
                    label="Lire sur la machine"
                    icon={<Icon icon={RefreshCw} />}
                    isLoading={lecture !== null}
                    isDisabled={machine.probleme !== null}
                    tooltip="Relit le modèle, les profils et les recettes. Ne change rien sur la machine."
                    onClick={() => void agir(toutLire)}
                />
            </HStack>
            {lecture && (
                <ProgressBar
                    label={lecture.label}
                    value={lecture.faits}
                    max={lecture.total}
                    hasValueLabel
                    formatValueLabel={(faits, total) => `${faits} sur ${total}`}
                />
            )}
            <TabList value={onglet} onChange={setOnglet} hasDivider>
                <Tab value="boissons" label="Boissons" />
                <Tab value="recettes" label="Mes recettes" />
            </TabList>
            {!catalogue.donnees && !catalogue.erreur && (
                <Grid columns={COLONNES} gap={3} role="status" aria-label="Chargement des boissons">
                    {ATTENTE.map((i) => (
                        <Skeleton key={i} index={i} height={HAUTEUR_CARTE} radius={4} />
                    ))}
                </Grid>
            )}
            {catalogue.donnees && onglet === 'boissons' && (
                <LesBoissons
                    catalogue={catalogue.donnees}
                    blocage={blocage}
                    onPreparer={preparer}
                    onRegler={setEdition}
                />
            )}
            {catalogue.donnees && onglet === 'recettes' && (
                <MesRecettes
                    recettes={recettes.donnees?.recipes ?? []}
                    catalogue={catalogue.donnees}
                    blocage={blocage}
                    onPreparer={preparerRecette}
                    onModifier={setEdition}
                    onSupprimer={supprimer}
                />
            )}
            {edition && (
                <Editeur
                    key={edition.recette?.id ?? edition.boisson.id}
                    boisson={edition.boisson}
                    initial={edition.recette?.params}
                    nomRecette={edition.recette?.name}
                    profil={nomProfil(edition.recette?.profileId ?? profil.id)}
                    blocage={blocage}
                    onFermer={() => setEdition(null)}
                    onPreparer={(reglages) => preparer(edition.boisson, reglages)}
                    onEnregistrer={(nom, reglages) => enregistrer(edition, nom, reglages)}
                    onArreter={suivi.enCours && !interdit ? arreter : null}
                />
            )}
            {demande && (
                <AlertDialog
                    isOpen
                    onOpenChange={(ouvert) => !ouvert && setDemande(null)}
                    title={demande.titre}
                    description={demande.description}
                    cancelLabel="Annuler"
                    actionLabel={demande.action}
                    actionVariant={demande.danger ? 'destructive' : 'primary'}
                    isActionLoading={envoi}
                    onAction={() => void confirmer(demande)}
                />
            )}
        </VStack>
    );
}

export default function Boissons({ vue: initiale }: { vue: Vue }) {
    const { vue, branche } = useEtat(initiale);
    const { machine, choisir } = useMachineChoisie(vue.machines);

    return (
        <Cadre titre="Boissons" branche={branche}>
            {!vue.commandes && (
                <Banner
                    status="info"
                    title="Lecture seule"
                    description="Ce serveur refuse les préparations tant que COFFEELINK_COMMANDES vaut false."
                />
            )}
            <ChoixMachine machines={vue.machines} machine={machine} onChoisir={choisir} />
            {machine ? (
                <Machine key={machine.id} machine={machine} commandes={vue.commandes} />
            ) : (
                <EmptyState title="Aucune machine" />
            )}
        </Cadre>
    );
}
