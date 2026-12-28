import { Banner } from '@astryxdesign/core/Banner';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { ProgressBar } from '@astryxdesign/core/ProgressBar';
import { Selector } from '@astryxdesign/core/Selector';
import { Text } from '@astryxdesign/core/Text';
import { useState, type ReactNode } from 'react';

import { Cadre } from './Cadre';
import { nomMachine, useEtat, type Vue, type VueMachine } from './etat';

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
    const [choisie, setChoisie] = useState(initiale.machines[0]?.id);
    const machine = vue.machines.find((m) => m.id === choisie);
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
            {vue.machines.length > 1 && (
                <Selector
                    label="Machine"
                    options={vue.machines.map((m) => ({ value: m.id, label: nomMachine(m) }))}
                    value={choisie}
                    onChange={(id) => id && setChoisie(id)}
                />
            )}
            {machine?.probleme && (
                <Banner status="warning" title="Machine injoignable" description={machine.probleme} />
            )}
            {machine ? children(machine, interdit) : <EmptyState title="Aucune machine" />}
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
