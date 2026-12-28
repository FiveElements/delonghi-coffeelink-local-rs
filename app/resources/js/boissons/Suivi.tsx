import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { HStack } from '@astryxdesign/core/HStack';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { StatusDot } from '@astryxdesign/core/StatusDot';
import { Text } from '@astryxdesign/core/Text';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { VStack } from '@astryxdesign/core/VStack';

import type { Suivi as EtatSuivi } from '../boissons';
import { AGE_PERIME, libelleAlarme, libelleEtape, libelleEtat, type Monitor, type VueMachine } from '../etat';

const VEILLE = 0x04;

function Etat({ monitor, perime }: { monitor: Monitor | null; perime: boolean }) {
    if (!monitor) return <Text color="secondary">État inconnu : la machine n'a encore rien envoyé.</Text>;
    const alarmes = monitor.alarms.filter((a) => !a.ignored);
    const ton = perime || monitor.stateByte === VEILLE ? 'neutral' : alarmes.length ? 'warning' : 'success';
    return (
        <VStack gap={1}>
            <HStack gap={2} vAlign="center" wrap="wrap">
                <StatusDot variant={ton} label={perime ? 'État ancien' : 'État actuel'} />
                <Text weight="semibold">{libelleEtat(monitor.stateByte)}</Text>
                <Text color="secondary">
                    lu <Timestamp value={new Date(monitor.at).toISOString()} format="relative" isLive />
                </Text>
            </HStack>
            {alarmes.length > 0 && <Text>{alarmes.map(libelleAlarme).join(', ')}</Text>}
        </VStack>
    );
}

interface Props {
    machine: VueMachine;
    suivi: EtatSuivi;
    maintenant: number;
    /** Le nom de la boisson suivie, si elle est connue. */
    nom: string | null;
    /** Pourquoi rien ne peut agir sur la machine, s'il y a une raison. */
    interdit: string | null;
    onArreter: () => void;
    onAlimenter: (allumer: boolean) => void;
    onLireEtat: () => void;
}

/** L'état de la machine, et la préparation en cours avec son arrêt. Reste visible quand on défile. */
export function Suivi({ machine, suivi, maintenant, nom, interdit, onArreter, onAlimenter, onLireEtat }: Props) {
    const { monitor } = machine;
    const perime = !monitor || maintenant - monitor.at > AGE_PERIME;
    // Une commande attend la fin de la précédente, parfois de longues secondes.
    const demandee = machine.file.attente.some((t) => t.rang === 1 && t.faits < t.total);
    const { progression, enCours, arretDemande, manquee } = suivi;
    const contenu = enCours ? (
        <VStack gap={3}>
            {progression ? (
                <ProgressBar
                    label={`${nom ?? 'Préparation'} — ${libelleEtape(progression.etapeCle)}`}
                    value={progression.pourcent ?? 0}
                    isIndeterminate={progression.pourcent === null}
                    hasValueLabel
                />
            ) : (
                <ProgressBar
                    label={`${nom ?? 'Préparation'} — demandée, en attente de nouvelles de la machine`}
                    value={0}
                    isIndeterminate
                />
            )}
            <Button
                label={arretDemande ? 'Arrêt demandé' : 'Arrêter la préparation'}
                variant="destructive"
                size="lg"
                width="100%"
                isLoading={arretDemande}
                isDisabled={interdit !== null}
                tooltip={interdit ?? undefined}
                onClick={onArreter}
            />
        </VStack>
    ) : (
        <HStack gap={4} justify="between" vAlign="center" wrap="wrap">
            <Etat monitor={monitor} perime={perime} />
            <HStack gap={2} wrap="wrap">
                {perime ? (
                    <Button
                        label="Lire l'état"
                        isDisabled={machine.probleme !== null}
                        tooltip={machine.probleme ?? undefined}
                        isLoading={machine.file.total > 0}
                        onClick={onLireEtat}
                    />
                ) : (
                    <Button
                        label={monitor.stateByte === VEILLE ? 'Allumer' : 'Éteindre'}
                        isLoading={demandee}
                        isDisabled={interdit !== null}
                        tooltip={interdit ?? undefined}
                        onClick={() => onAlimenter(monitor.stateByte === VEILLE)}
                    />
                )}
            </HStack>
        </HStack>
    );
    return (
        <VStack gap={3}>
            <Card elevation={enCours ? 'med' : 'none'}>{contenu}</Card>
            {manquee && !enCours && (
                <Banner
                    status="warning"
                    title={`${manquee.label} : ${manquee.etat === 'annulee' ? 'annulée' : 'sans nouvelles de la machine'}`}
                    description={
                        manquee.etat === 'annulee'
                            ? manquee.motif
                            : 'La commande a pu lui parvenir : regarder la machine avant de recommencer.'
                    }
                />
            )}
        </VStack>
    );
}
