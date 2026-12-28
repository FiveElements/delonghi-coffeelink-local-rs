import { RadioList, RadioListItem } from '@astryxdesign/core/RadioList';
import type { ReactNode } from 'react';

interface Props {
    label: string;
    valeur: number;
    options: { valeur: number; label: string; image?: ReactNode }[];
    onChange: (valeur: number) => void;
}

/** Une réponse parmi quelques-unes, toutes visibles : les comparer est la question. */
export function Choix({ label, valeur, options, onChange }: Props) {
    return (
        <RadioList label={label} value={String(valeur)} onChange={(v: string) => onChange(Number(v))}>
            {options.map((o) => (
                <RadioListItem key={o.valeur} value={String(o.valeur)} label={o.label} startContent={o.image} />
            ))}
        </RadioList>
    );
}
