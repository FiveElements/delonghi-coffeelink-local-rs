import { Selector } from '@astryxdesign/core/Selector';

import { nomMachine, type VueMachine } from './etat';

interface Props {
    machines: VueMachine[];
    /** Celle qui est montrée ; `undefined` si elle vient d'être retirée. */
    machine: VueMachine | undefined;
    onChoisir: (id: string) => void;
}

/** Le choix de la machine, commun aux pages. Invisible tant qu'il n'y a rien à choisir. */
export function ChoixMachine({ machines, machine, onChoisir }: Props) {
    if (machines.length === 0 || (machines.length === 1 && machine)) return null;
    return (
        <Selector
            label="Machine"
            placeholder="Choisir une machine"
            description={machine ? undefined : "La machine affichée n'existe plus : en choisir une autre."}
            options={machines.map((m) => ({ value: m.id, label: nomMachine(m) }))}
            value={machine?.id}
            onChange={(id) => id && onChoisir(id)}
        />
    );
}
