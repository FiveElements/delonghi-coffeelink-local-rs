import { AlertDialog } from '@astryxdesign/core/AlertDialog';
import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { Skeleton } from '@astryxdesign/core/Skeleton';
import { Text } from '@astryxdesign/core/Text';
import { Token } from '@astryxdesign/core/Token';
import { VStack } from '@astryxdesign/core/VStack';
import { Bean, BookmarkPlus, Plus, RefreshCw, SlidersHorizontal } from 'lucide-react';
import { useState } from 'react';

import { Cadre } from '../Cadre';
import { ChoixMachine } from '../ChoixMachine';
import { appeler, useEtat, raison, type Vue, type VueMachine } from '../etat';
import { useMachineChoisie } from '../machine';
import { Affiche } from '../grains/Affiche';
import { Affinage } from '../grains/Affinage';
import { Creation } from '../grains/Creation';
import {
    adressePhoto,
    brouillonDe,
    decrire,
    nomGrain,
    sansPhoto,
    suivreFile,
    useGrains,
    type Brouillon,
    type Fiche,
    type Grain,
    type Mesure,
    type Reglages,
} from '../grains/donnees';
import { EditionFiche, EditionProfil } from '../grains/Edition';
import { Refus } from '../Refus';

/** Les emplacements que la machine laisse écrire. */
const EMPLACEMENTS = [1, 2, 3, 4, 5];

const COLONNES = { minWidth: 320, max: 3 };

/** Le temps de lire la base : trois fiches de la hauteur ordinaire. */
const ATTENTE = [0, 1, 2];
const HAUTEUR_FICHE = 152;

type Fenetre =
    | { type: 'profil'; grain: Grain; brouillon: Brouillon }
    /** `brouillon` : la saisie à retrouver en sortant, quand on vient du profil. */
    | { type: 'affinage'; grain: Grain; brouillon: Brouillon | null }
    | { type: 'fiche'; fiche: Fiche; brouillon: Brouillon }
    | { type: 'creation' };

interface Confirmation {
    titre: string;
    description: string;
    action: string;
    destructif?: boolean;
    agir: () => Promise<void>;
}

const PERSISTANT = 'La machine garde ce changement, même éteinte.';
const POST = (corps: unknown) => ({ method: 'POST', corps });

function Grains({ machine, commandes }: { machine: VueMachine; commandes: boolean }) {
    const { tableau, erreur: illisible, relire } = useGrains(machine.id, machine.enregistrements);
    const [fenetre, setFenetre] = useState<Fenetre | null>(null);
    const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
    const [enCours, setEnCours] = useState(false);
    const [message, setMessage] = useState<string | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);
    const suivi = suivreFile(machine.file);
    const blocage = machine.probleme ?? (commandes ? null : 'Ce serveur est en lecture seule.');

    function ouvrir(suivante: Fenetre | null) {
        setErreur(null);
        setMessage(null);
        setFenetre(suivante);
    }
    function reussir(texte: string) {
        ouvrir(null);
        setMessage(texte);
        relire();
    }
    /** Un refus laisse la saisie ouverte, avec la phrase du serveur. */
    async function tenter(geste: () => Promise<void>) {
        setErreur(null);
        setMessage(null);
        try {
            await geste();
        } catch (e) {
            setErreur(raison(e));
        }
    }
    async function confirmer({ agir }: Confirmation) {
        setEnCours(true);
        await tenter(agir);
        setEnCours(false);
        setConfirmation(null);
    }

    const lire = () =>
        tenter(async () => {
            await appeler('beanadapt/scan', machine.id, POST({}));
        });
    const activer = (grain: Grain) =>
        setConfirmation({
            titre: `Utiliser « ${nomGrain(grain.name)} » ?`,
            description: `Le profil ${grain.index} devient celui que la machine applique à ses prochains cafés.`,
            action: 'Activer',
            agir: async () => {
                await appeler('command', machine.id, POST({ action: 'selectBean', beanId: grain.index }));
                reussir(`Choix du profil ${grain.index} demandé à la machine.`);
            },
        });
    function ecrire(index: number, source: Brouillon | Fiche, visible = true) {
        const { name, grinder, temperature, aroma } = source;
        const actuel = tableau?.beans.find((b) => b.index === index);
        setConfirmation({
            titre: visible ? `Écrire le profil ${index} ?` : `Supprimer le profil ${index} ?`,
            description: visible
                ? `« ${name} » (${decrire(source)}) remplace ${actuel ? `« ${nomGrain(actuel.name)} »` : 'le contenu de cet emplacement, qui n’a pas été lu'}. ${PERSISTANT}`
                : `« ${nomGrain(actuel?.name ?? null)} » disparaît de la liste de la machine. ${PERSISTANT}`,
            action: visible ? 'Écrire' : 'Supprimer',
            destructif: !visible,
            agir: async () => {
                const corps = { index, name, grinder, temperature, aroma, visible };
                await appeler('beanadapt/save', machine.id, POST(corps));
                reussir(`${visible ? 'Écriture' : 'Suppression'} du profil ${index} demandée à la machine.`);
            },
        });
    }
    async function memoriser(brouillon: Brouillon, id?: string) {
        await appeler('beanpresets', machine.id, POST({ ...brouillon, id }));
        reussir(`« ${nomGrain(brouillon.name)} » est mémorisé sur ce serveur.`);
    }
    const oublier = (fiche: Fiche) =>
        setConfirmation({
            titre: `Oublier « ${nomGrain(fiche.name)} » ?`,
            description: 'La configuration et sa photo sont effacées de ce serveur. La machine ne change pas.',
            action: 'Oublier',
            destructif: true,
            agir: async () => {
                await appeler(`beanpresets?id=${encodeURIComponent(fiche.id)}`, machine.id, { method: 'DELETE' });
                reussir(`« ${nomGrain(fiche.name)} » est oublié.`);
            },
        });

    function dialogue() {
        if (confirmation) {
            return (
                <AlertDialog
                    isOpen
                    onOpenChange={(ouvert) => !ouvert && !enCours && setConfirmation(null)}
                    title={confirmation.titre}
                    description={confirmation.description}
                    actionLabel={confirmation.action}
                    actionVariant={confirmation.destructif ? 'destructive' : 'primary'}
                    cancelLabel="Annuler"
                    isActionLoading={enCours}
                    onAction={() => void confirmer(confirmation)}
                />
            );
        }
        if (!fenetre || !tableau) return null;
        const commun = {
            machine: machine.id,
            bornes: tableau.bounds,
            erreur,
            message,
            blocage,
            onFermer: () => ouvrir(null),
        };
        switch (fenetre.type) {
            case 'profil': {
                const { brouillon } = fenetre;
                // Relu après l'enregistrement du visuel, qui laisse la fenêtre ouverte.
                const grain = tableau.beans.find((b) => b.index === fenetre.grain.index) ?? fenetre.grain;
                const { roast, image } = brouillon;
                return (
                    <EditionProfil
                        {...commun}
                        grain={grain}
                        brouillon={brouillon}
                        onChange={(b) => setFenetre({ ...fenetre, brouillon: b })}
                        onEcrire={() => ecrire(grain.index, brouillon)}
                        onSupprimer={() => ecrire(grain.index, brouillonDe(grain), false)}
                        onMemoriser={() => tenter(() => memoriser(brouillon))}
                        onAffiner={() => ouvrir({ type: 'affinage', grain, brouillon })}
                        onVisuel={() =>
                            tenter(async () => {
                                await appeler('beans/visual', machine.id, POST({ index: grain.index, roast, image }));
                                // Les réglages, eux, ne sont pas écrits : la saisie reste ouverte.
                                setFenetre((f) =>
                                    f?.type === 'profil' ? { ...f, brouillon: sansPhoto(f.brouillon, image) } : f,
                                );
                                setMessage(`Le visuel du profil ${grain.index} est enregistré sur ce serveur.`);
                                relire();
                            })
                        }
                    />
                );
            }
            case 'fiche': {
                const { fiche, brouillon } = fenetre;
                return (
                    <EditionFiche
                        {...commun}
                        fiche={fiche}
                        brouillon={brouillon}
                        emplacements={EMPLACEMENTS.map((index) => ({
                            index,
                            name: tableau.beans.find((b) => b.index === index)?.name ?? null,
                        }))}
                        onChange={(b) => setFenetre({ ...fenetre, brouillon: b })}
                        onEnregistrer={() => tenter(() => memoriser(brouillon, fiche.id))}
                        onEcrire={(index) => ecrire(index, fiche)}
                        onOublier={() => oublier(fiche)}
                    />
                );
            }
            case 'affinage': {
                const { grain, brouillon } = fenetre;
                const retour = brouillon && { type: 'profil' as const, grain, brouillon };
                return (
                    <Affinage
                        machine={machine.id}
                        grain={grain}
                        mesure={tableau.activeBean?.index === grain.index ? tableau.sync : null}
                        onFermer={() => ouvrir(retour)}
                        onReprendre={({ grinder, temperature, aroma }: Reglages) =>
                            ouvrir({
                                type: 'profil',
                                grain,
                                brouillon: { ...(brouillon ?? brouillonDe(grain)), grinder, temperature, aroma },
                            })
                        }
                    />
                );
            }
            case 'creation':
                return (
                    <Creation
                        machine={machine.id}
                        bornes={tableau.bounds}
                        onFermer={commun.onFermer}
                        onCreer={memoriser}
                    />
                );
        }
    }

    return (
        <>
            {machine.probleme && <Banner status="warning" title="Machine injoignable" description={machine.probleme} />}
            {!machine.probleme && !commandes && (
                <Banner
                    status="info"
                    title="Lecture seule"
                    description="Lire les profils et gérer les configurations de ce serveur reste possible. Écrire dans la machine est refusé : COFFEELINK_COMMANDES est désactivé."
                />
            )}
            {illisible && <Banner status="error" title="Profils indisponibles" description={illisible} />}
            {!fenetre && <Refus titre="Action refusée" raison={erreur} />}
            {message && !fenetre && <Banner status="info" title={message} />}
            {suivi.echec && (
                <Banner status="warning" title={`${suivi.echec.label} : échec`} description={suivi.echec.motif} />
            )}
            {suivi.enCours?.etat === 'encours' && (
                <ProgressBar
                    label={suivi.enCours.label}
                    value={suivi.enCours.faits}
                    isIndeterminate={suivi.enCours.total === 1}
                    max={suivi.enCours.total}
                    hasValueLabel
                    formatValueLabel={(faits, total) => `${faits} sur ${total}`}
                />
            )}
            {suivi.enCours?.etat === 'attente' && (
                <Text color="secondary">{suivi.enCours.label} : en attente, la machine viendra la chercher.</Text>
            )}

            <VStack gap={4}>
                <HStack gap={4} justify="between" vAlign="center" wrap="wrap">
                    <Heading level={2}>Dans la machine</Heading>
                    <Button
                        label="Lire les profils"
                        icon={<Icon icon={RefreshCw} />}
                        isLoading={suivi.enCours !== null}
                        isDisabled={machine.probleme !== null}
                        clickAction={lire}
                    />
                </HStack>
                {tableau?.activeBean?.disagree && (
                    <Banner
                        status="warning"
                        title="Profil actif incertain"
                        description="Les dernières lectures ne désignent pas le même profil. Relire la liste."
                    />
                )}
                {tableau && tableau.beans.length === 0 && (
                    <EmptyState
                        icon={<Icon icon={Bean} size="lg" />}
                        title="Aucun profil lu"
                        description="Lire les profils lance l'écoute de la machine, et ne change rien à ses réglages."
                    />
                )}
                <Grid columns={COLONNES} gap={4}>
                    {!tableau &&
                        !illisible &&
                        ATTENTE.map((i) => <Skeleton key={i} index={i} height={HAUTEUR_FICHE} radius={4} />)}
                    {tableau?.beans.map((grain) => (
                        <Profil
                            key={grain.index}
                            machine={machine.id}
                            grain={grain}
                            actif={tableau.activeBean?.index === grain.index}
                            mesure={tableau.sync}
                            blocage={blocage}
                            onActiver={() => activer(grain)}
                            onAffiner={() => ouvrir({ type: 'affinage', grain, brouillon: null })}
                            onRegler={() => ouvrir({ type: 'profil', grain, brouillon: brouillonDe(grain) })}
                        />
                    ))}
                </Grid>
            </VStack>

            <VStack gap={4}>
                <HStack gap={4} justify="between" vAlign="center" wrap="wrap">
                    <Heading level={2}>Mémorisées sur ce serveur</Heading>
                    <Button
                        label="Nouvelle configuration"
                        icon={<Icon icon={Plus} />}
                        isDisabled={!tableau}
                        onClick={() => ouvrir({ type: 'creation' })}
                    />
                </HStack>
                {tableau && tableau.presets.length === 0 && (
                    <EmptyState
                        icon={<Icon icon={BookmarkPlus} size="lg" />}
                        title="Aucune configuration"
                        description="Garder ici les réglages d'un café permet de les remettre dans la machine plus tard."
                    />
                )}
                <Grid columns={COLONNES} gap={4}>
                    {tableau?.presets.map((fiche) => (
                        <Affiche
                            key={fiche.id}
                            objet={fiche}
                            photo={adressePhoto(machine.id, fiche)}
                            actions={
                                <Button
                                    label="Ouvrir"
                                    onClick={() => ouvrir({ type: 'fiche', fiche, brouillon: brouillonDe(fiche) })}
                                />
                            }
                        />
                    ))}
                </Grid>
            </VStack>
            {dialogue()}
        </>
    );
}

interface PropsProfil {
    machine: string;
    grain: Grain;
    actif: boolean;
    mesure: Mesure;
    blocage: string | null;
    onActiver: () => void;
    onAffiner: () => void;
    onRegler: () => void;
}

function Profil({ machine, grain, actif, mesure, blocage, onActiver, onAffiner, onRegler }: PropsProfil) {
    const manque = mesure.permis === false ? mesure.seuil - (mesure.espressos ?? 0) : 0;
    const supprime = grain.visible === false;
    const reglable = EMPLACEMENTS.includes(grain.index);
    if (grain.isToggle) {
        return (
            <Card>
                <VStack gap={1}>
                    <Heading level={3}>Interrupteur de la fonction</Heading>
                    <Text color="secondary">
                        Le profil 0 n'est pas un café : la machine y range l'activation de Bean Adapt.
                    </Text>
                </VStack>
            </Card>
        );
    }
    return (
        <Affiche
            objet={grain}
            photo={adressePhoto(machine, grain)}
            enAvant={actif}
            repere={`Profil ${grain.index}`}
            marques={
                (actif || supprime) && (
                    <HStack gap={2} wrap="wrap">
                        {actif && <Token label="Actif" color="green" />}
                        {supprime && <Token label="Supprimé" />}
                    </HStack>
                )
            }
            actions={
                reglable && (
                    <>
                        {actif && (
                            <Button
                                label={
                                    manque > 0 ? `Affiner : encore ${manque} café${manque > 1 ? 's' : ''}` : 'Affiner'
                                }
                                isDisabled={manque > 0}
                                onClick={onAffiner}
                            />
                        )}
                        {!actif && !supprime && (
                            <Button
                                label="Activer"
                                isDisabled={blocage !== null}
                                tooltip={blocage ?? undefined}
                                onClick={onActiver}
                            />
                        )}
                        <Button label="Régler" icon={<Icon icon={SlidersHorizontal} />} onClick={onRegler} />
                    </>
                )
            }
        />
    );
}

export default function PageGrains({ vue: initiale }: { vue: Vue }) {
    const { vue, branche } = useEtat(initiale);
    const { machine, choisir } = useMachineChoisie(vue.machines);
    return (
        <Cadre
            titre="Grains"
            branche={branche}
            description="Mouture, température et arôme de chaque café. Tout se calcule ici, sans le cloud De'Longhi."
        >
            <ChoixMachine machines={vue.machines} machine={machine} onChoisir={choisir} />
            {machine && <Grains key={machine.id} machine={machine} commandes={vue.commandes} />}
        </Cadre>
    );
}
