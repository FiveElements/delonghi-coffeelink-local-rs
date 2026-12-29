import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { StackItem } from '@astryxdesign/core/Stack';
import { StatusDot } from '@astryxdesign/core/StatusDot';
import { Text } from '@astryxdesign/core/Text';
import { Timestamp } from '@astryxdesign/core/Timestamp';
import { VStack } from '@astryxdesign/core/VStack';
import { Power, RefreshCw, Square } from 'lucide-react';
import type { CSSProperties } from 'react';

import { direMotif, type Suivi as EtatSuivi } from '../boissons';
import { AGE_PERIME, libelleAlarme, libelleEtape, libelleEtat, type Monitor, type VueMachine } from '../etat';
import { Vitrine } from './Vitrine';

const VEILLE = 0x04;

/** La largeur du dessin de la boisson qui coule. */
const APERCU = 88;
const DESSIN: CSSProperties = { flexShrink: 0, overflow: 'hidden', borderRadius: 'var(--radius-element)' };

function Etat({ monitor, perime }: { monitor: Monitor | null; perime: boolean }) {
    if (!monitor) return <Text color="secondary">État inconnu : la machine n'a encore rien envoyé.</Text>;
    const alarmes = monitor.alarms.filter((a) => !a.ignored);
    const ton = perime || monitor.stateByte === VEILLE ? 'neutral' : alarmes.length ? 'warning' : 'success';
    return (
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
            {alarmes.length > 0 && (
                <HStack gap={2} vAlign="center">
                    <Icon icon="warning" color="warning" size="sm" />
                    <Text weight="semibold">{alarmes.map(libelleAlarme).join(', ')}</Text>
                </HStack>
            )}
        </VStack>
    );
}

/** Ce qui coule, lisible à deux mètres : la boisson, l'étape, le pourcentage. */
function EnCours({ progression, nom, boisson }: { progression: Monitor | null; nom: string; boisson: number | null }) {
    const etape = progression ? libelleEtape(progression.etapeCle) : 'demandée, en attente de nouvelles de la machine';
    const pourcent = progression?.pourcent ?? null;
    return (
        <HStack gap={3} vAlign="center">
            <VStack width={APERCU} style={DESSIN}>
                <Vitrine id={boisson} icone={null} ratio={1} />
            </VStack>
            <StackItem size="fill">
                <VStack gap={2}>
                    <HStack gap={3} vAlign="center" justify="between">
                        <VStack>
                            <Text type="large" weight="bold">
                                {nom}
                            </Text>
                            <Text color="secondary">{etape}</Text>
                        </VStack>
                        {pourcent !== null && (
                            <Text type="display-2" weight="bold" color="accent" hasTabularNumbers textWrap="nowrap">
                                {pourcent} %
                            </Text>
                        )}
                    </HStack>
                    <ProgressBar
                        label={`${nom} — ${etape}`}
                        isLabelHidden
                        value={pourcent ?? 0}
                        isIndeterminate={pourcent === null}
                    />
                </VStack>
            </StackItem>
        </HStack>
    );
}

interface PropsArret {
    suivi: EtatSuivi;
    interdit: string | null;
    onArreter: () => void;
}

/** L'arrêt, toujours redemandable : une demande déjà partie ne prouve pas que la machine s'arrête. */
export function Arret({ suivi: { arretDemande, arretManque }, interdit, onArreter }: PropsArret) {
    return (
        <VStack gap={3}>
            {arretManque && (
                <Banner
                    role="alert"
                    status="error"
                    title={arretManque.etat === 'annulee' ? "L'arrêt n'est pas parti" : "L'arrêt n'est pas confirmé"}
                    description={`Si la boisson coule encore, l'arrêter avec le bouton de la machine.${direMotif(arretManque)}`}
                />
            )}
            {arretDemande && (
                <Text role="status" color="secondary">
                    Arrêt demandé, pas encore confirmé par la machine.
                </Text>
            )}
            <Button
                label={arretDemande || arretManque ? 'Arrêter encore' : 'Arrêter la préparation'}
                variant="arret"
                icon={<Icon icon={Square} fill="currentColor" />}
                size="lg"
                width="100%"
                isDisabled={interdit !== null}
                tooltip={interdit ?? undefined}
                onClick={onArreter}
            />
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
    const { boisson, progression, enCours, arretUtile, manquee } = suivi;
    const arret = <Arret suivi={suivi} interdit={interdit} onArreter={onArreter} />;
    const contenu = enCours ? (
        <VStack gap={3}>
            <EnCours progression={progression} nom={nom ?? 'Préparation'} boisson={boisson} />
            {arret}
        </VStack>
    ) : (
        <HStack gap={4} vAlign="center">
            <StackItem size="fill">
                <Etat monitor={monitor} perime={perime} />
            </StackItem>
            <StackItem>
                {perime ? (
                    <Button
                        label="Lire l'état"
                        isDisabled={machine.probleme !== null}
                        tooltip={machine.probleme ?? undefined}
                        isLoading={machine.file.total > 0}
                        icon={<Icon icon={RefreshCw} />}
                        onClick={onLireEtat}
                    />
                ) : (
                    <Button
                        label={monitor.stateByte === VEILLE ? 'Allumer' : 'Éteindre'}
                        icon={<Icon icon={Power} />}
                        variant={monitor.stateByte === VEILLE ? 'primary' : 'secondary'}
                        isLoading={demandee}
                        isDisabled={interdit !== null}
                        tooltip={interdit ?? undefined}
                        onClick={() => onAlimenter(monitor.stateByte === VEILLE)}
                    />
                )}
            </StackItem>
        </HStack>
    );
    return (
        <VStack gap={3}>
            <Card elevation={enCours ? 'med' : 'none'}>{contenu}</Card>
            {manquee && !enCours && (
                <Banner
                    status="warning"
                    title={`${manquee.label} : ${manquee.etat === 'annulee' ? 'annulée' : 'issue inconnue'}`}
                    description={
                        manquee.etat === 'annulee'
                            ? manquee.motif
                            : `La commande a pu lui parvenir : regarder la machine avant de recommencer.${direMotif(manquee)}`
                    }
                />
            )}
            {arretUtile && !enCours && arret}
        </VStack>
    );
}
