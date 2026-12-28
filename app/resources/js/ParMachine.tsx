import { Banner } from '@astryxdesign/core/Banner';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Icon } from '@astryxdesign/core/Icon';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { Text } from '@astryxdesign/core/Text';
import { Plug } from 'lucide-react';
import type { ReactNode } from 'react';

import { Cadre } from './Cadre';
import { ChoixMachine } from './ChoixMachine';
import { useEtat, type Vue, type VueMachine } from './etat';
import { useMachineChoisie } from './machine';

interface Props {
    titre: string;
    description: string;
    vue: Vue;
    /** `interdit` dit pourquoi rien ne peut être écrit, ou rien. */
    children: (machine: VueMachine, interdit: string | null) => ReactNode;
}

/** Une page qui porte sur une machine à la fois. */
export function ParMachine({ titre, description, vue: initiale, children }: Props) {
    const { vue, branche } = useEtat(initiale);
    const { machine, choisir } = useMachineChoisie(vue.machines);
    const interdit = vue.commandes
        ? (machine?.probleme ?? null)
        : 'Lecture seule : ce serveur refuse les écritures (COFFEELINK_COMMANDES).';

    return (
        <Cadre titre={titre} description={description} branche={branche}>
            {!vue.commandes && (
                <Banner
                    status="info"
                    title="Lecture seule"
                    description="Ce serveur n'écrit rien dans la machine tant que COFFEELINK_COMMANDES vaut false."
                />
            )}
            <ChoixMachine machines={vue.machines} machine={machine} onChoisir={choisir} />
            {machine?.probleme && (
                <Banner status="warning" title="Machine injoignable" description={machine.probleme} />
            )}
            {machine
                ? children(machine, interdit)
                : vue.machines.length === 0 && (
                      <EmptyState
                          icon={<Icon icon={Plug} size="lg" />}
                          title="Aucune machine"
                          description="En déclarer une sur la page Machines."
                      />
                  )}
        </Cadre>
    );
}

/** Où en est ce qui a été demandé à la machine, et ce qui n'a pas abouti. */
export function Avancement({ machine }: { machine: VueMachine }) {
    const { encours, attente, finies } = machine.file;
    const derniere = finies[0];
    if (encours) {
        return (
            <ProgressBar
                label={encours.label}
                value={encours.faits}
                max={encours.total}
                hasValueLabel
                formatValueLabel={(faits, total) => `${faits} sur ${total}`}
            />
        );
    }
    if (attente.length) return <Text color="secondary">Demande en attente : la machine viendra la chercher.</Text>;
    if (derniere?.etat !== 'echouee') return null;
    return <Banner status="warning" title={`${derniere.label} : échec`} description={derniere.motif} />;
}
