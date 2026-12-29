import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Grid } from '@astryxdesign/core/Grid';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { NumberInput } from '@astryxdesign/core/NumberInput';
import { Skeleton } from '@astryxdesign/core/Skeleton';
import { Slider } from '@astryxdesign/core/Slider';
import { StackItem } from '@astryxdesign/core/Stack';
import { Switch } from '@astryxdesign/core/Switch';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import { RefreshCw } from 'lucide-react';
import { useState } from 'react';

import { useActions } from '../actions';
import { useLecture } from '../boissons';
import { Confirmer } from '../Confirmer';
import type { Vue, VueMachine } from '../etat';
import { Avancement, ParMachine } from '../ParMachine';
import { Refus } from '../Refus';
import { ReglageConfirmations } from '../ReglageConfirmations';
import {
    ecart,
    enClair,
    origine,
    reglagesEnCours,
    trier,
    type Envoi,
    type Option,
    type Reglage,
    type Reglages as Reponse,
} from '../reglages';

const COLONNES = { minWidth: 300, max: 3 };

/** Le temps de lire la base : des fiches de la hauteur ordinaire. */
const ATTENTE = [0, 1, 2];
const HAUTEUR_FICHE = 248;

const PERSISTANT =
    "La valeur est écrite dans la machine et y reste après l'extinction. Elle est relue ensuite, pour vérifier.";

function Valeur({
    reglage,
    interdit,
    onEcrire,
}: {
    reglage: Reglage;
    interdit: string | null;
    onEcrire: (valeur: number) => void;
}) {
    const { min, max, label, value } = reglage;
    const [saisie, setSaisie] = useState<number | null>(null);
    const choisie = saisie ?? value ?? min;
    const [rejetee, setRejetee] = useState(false);
    const inchangee = saisie === null || saisie === value;
    const refus =
        interdit ?? (rejetee ? "Corriger d'abord la valeur refusée." : inchangee ? 'Choisir une autre valeur.' : null);
    return (
        <>
            <Text type="large" weight="semibold">
                {value === null ? 'Non lu' : enClair(reglage, value)}
            </Text>
            <HStack gap={3} vAlign="end">
                <StackItem size="fill">
                    <Slider
                        label={`${label}, nouvelle valeur`}
                        isLabelHidden
                        min={min}
                        max={max}
                        value={choisie}
                        onChange={(v: number) => setSaisie(v)}
                        valueDisplay="none"
                        width="100%"
                    />
                </StackItem>
                <NumberInput
                    label={`${label}, valeur exacte`}
                    isLabelHidden
                    isIntegerOnly
                    isWheelEnabled={false}
                    min={min}
                    max={max}
                    value={saisie ?? value}
                    onChange={setSaisie}
                    onEntryErrorChange={(e) => setRejetee(e !== null)}
                    width={88}
                />
            </HStack>
            <Text type="supporting">
                {saisie === null ? `De ${min} à ${max}` : `À écrire : ${enClair(reglage, choisie)}`}
            </Text>
            <Button
                label={`Écrire ${label}`}
                variant="primary"
                isDisabled={refus !== null}
                tooltip={refus ?? undefined}
                onClick={() => onEcrire(choisie)}
            >
                Écrire
            </Button>
        </>
    );
}

function Options({
    reglage,
    interdit,
    onBasculer,
}: {
    reglage: Reglage;
    interdit: string | null;
    onBasculer: (option: Option, actif: boolean) => void;
}) {
    // Elles partagent un octet : en changer une réécrit les autres telles qu'on les connaît.
    const refus = interdit ?? (reglage.fresh ? null : "Relire d'abord les réglages : les options s'écrivent ensemble.");
    return (
        <>
            {refus && <Text color="secondary">{refus}</Text>}
            {reglage.bits?.map((b) => (
                <Switch
                    key={b.cle}
                    label={b.value === null ? `${b.label} (non lu)` : b.label}
                    labelPosition="start"
                    labelSpacing="spread"
                    width="100%"
                    value={b.value === true}
                    isDisabled={refus !== null || b.value === null}
                    disabledMessage={refus ?? undefined}
                    onChange={(actif) => onBasculer(b, actif)}
                />
            ))}
        </>
    );
}

function Machine({ machine, interdit }: { machine: VueMachine; interdit: string | null }) {
    const actions = useActions(machine.id);
    const { agir, demander, poster, echec } = actions;
    // Une écriture change ce que la base sait sans que la machine ait encore rien envoyé.
    const [ecritures, setEcritures] = useState(0);
    const { donnees, erreur } = useLecture<Reponse>('settings', machine.id, machine.enregistrements + ecritures);
    const [envois, setEnvois] = useState<Record<number, Envoi>>({});

    const occupe = reglagesEnCours(machine);
    const blocage = interdit ?? (occupe ? "Un réglage est en cours d'écriture ou de lecture." : null);

    async function ecrire(corps: object) {
        const envoi = await poster<Envoi>('settings/write', corps);
        setEnvois((avant) => ({ ...avant, [envoi.addr]: envoi }));
        setEcritures((n) => n + 1);
    }

    const { proposes, absents } = trier(donnees?.reglages ?? []);
    const inconnu = donnees !== null && donnees.model === null;
    return (
        <VStack gap={6}>
            <Refus raison={echec} />
            {erreur && <Banner status="error" title="Réglages indisponibles" description={erreur} />}
            <HStack gap={4} justify="between" vAlign="center" wrap="wrap">
                <VStack>
                    <Heading level={2}>Dans la machine</Heading>
                    {donnees?.modelName && <Text color="secondary">{donnees.modelName}</Text>}
                </VStack>
                <Button
                    label="Lire les réglages"
                    icon={<Icon icon={RefreshCw} />}
                    isLoading={occupe}
                    isDisabled={machine.probleme !== null}
                    tooltip={machine.probleme ?? undefined}
                    onClick={() => void agir(() => poster('settings'))}
                />
            </HStack>
            <Avancement machine={machine} />
            {inconnu && (
                <Banner
                    status="info"
                    title="Modèle inconnu"
                    description="Les réglages proposés dépendent du modèle : le lire d'abord. Rien n'est changé sur la machine."
                    endContent={
                        <Button
                            label="Lire le modèle"
                            variant="primary"
                            isDisabled={machine.probleme !== null}
                            onClick={() => void agir(() => poster('model'))}
                        />
                    }
                />
            )}
            <Grid columns={COLONNES} gap={4}>
                {!donnees &&
                    !erreur &&
                    ATTENTE.map((i) => <Skeleton key={i} index={i} height={HAUTEUR_FICHE} radius={4} />)}
                {proposes.map((r) => {
                    const difference = occupe ? null : ecart(envois[r.addr], r);
                    return (
                        <Card key={r.addr}>
                            <VStack gap={4}>
                                <Heading level={3}>{r.label}</Heading>
                                {r.bits ? (
                                    <Options
                                        reglage={r}
                                        interdit={blocage}
                                        onBasculer={(option, on) =>
                                            demander({
                                                titre: `${on ? 'Activer' : 'Désactiver'} « ${option.label} » ?`,
                                                description: PERSISTANT,
                                                action: on ? 'Activer' : 'Désactiver',
                                                confirmer: () => ecrire({ cle: option.cle, on }),
                                            })
                                        }
                                    />
                                ) : (
                                    <Valeur
                                        // Une valeur relue remplace la saisie qui l'a produite.
                                        key={`${r.value}-${r.at}`}
                                        reglage={r}
                                        interdit={blocage}
                                        onEcrire={(value) =>
                                            demander({
                                                titre: `Régler « ${r.label} » à ${enClair(r, value)} ?`,
                                                description: `${r.value === null ? "La valeur actuelle n'a pas été lue." : `Valeur connue : ${enClair(r, r.value)}.`} ${PERSISTANT}`,
                                                action: 'Écrire',
                                                confirmer: () => ecrire({ cle: r.cle, value }),
                                            })
                                        }
                                    />
                                )}
                                <Text type="supporting">{origine(r)}</Text>
                                {difference && (
                                    <Banner status="warning" title="Valeur différente" description={difference} />
                                )}
                            </VStack>
                        </Card>
                    );
                })}
            </Grid>
            {!inconnu && absents.length > 0 && (
                <VStack gap={1}>
                    <Heading level={2}>Absents de ce modèle</Heading>
                    <Text color="secondary">{absents.join(' · ')}. Ces réglages ne sont jamais écrits.</Text>
                </VStack>
            )}
            <ReglageConfirmations />
            <Confirmer {...actions} />
        </VStack>
    );
}

export default function Reglages({ vue }: { vue: Vue }) {
    return (
        <ParMachine
            titre="Réglages"
            description="La configuration de la machine elle-même. Ce qui est écrit ici y reste après l'extinction."
            vue={vue}
        >
            {(machine, interdit) => <Machine key={machine.id} machine={machine} interdit={interdit} />}
        </ParMachine>
    );
}
