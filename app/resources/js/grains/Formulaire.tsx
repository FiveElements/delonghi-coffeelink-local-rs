import { Slider } from '@astryxdesign/core/Slider';
import { TextInput } from '@astryxdesign/core/TextInput';
import { VStack } from '@astryxdesign/core/VStack';

import { Choix } from './Choix';
import { LIBELLES, NOM_MAX, REGLAGES, TORREFACTIONS, type Brouillon, type Tableau } from './donnees';
import { ImageTorrefaction } from './Visuel';

interface Props {
    valeur: Brouillon;
    bornes: Tableau['bounds'];
    onChange: (valeur: Brouillon) => void;
}

/** Ce qui décrit un café. Ce formulaire n'envoie rien : c'est à la fenêtre qui le porte d'agir. */
export function Formulaire({ valeur, bornes, onChange }: Props) {
    return (
        <VStack gap={5}>
            <TextInput
                label="Nom"
                description={`${valeur.name.length} caractères sur les ${NOM_MAX} que retient la machine`}
                value={valeur.name}
                onChange={(name) => onChange({ ...valeur, name: name.slice(0, NOM_MAX) })}
                width="100%"
            />
            {REGLAGES.map((cle) => {
                const { min, max, verified } = bornes[cle];
                return (
                    <Slider
                        key={cle}
                        label={LIBELLES[cle]}
                        description={`De ${min} à ${max}${verified ? '' : ' : plage de prudence, non confirmée par la machine'}`}
                        min={min}
                        max={max}
                        value={valeur[cle]}
                        valueDisplay="text"
                        onChange={(v: number) => onChange({ ...valeur, [cle]: v })}
                    />
                );
            })}
            <Choix
                label="Torréfaction (gardée ici, jamais envoyée à la machine)"
                valeur={valeur.roast ?? 0}
                options={[
                    ...TORREFACTIONS.map((label, i) => ({
                        valeur: i + 1,
                        label,
                        image: <ImageTorrefaction niveau={i + 1} />,
                    })),
                    { valeur: 0, label: 'Non précisée' },
                ]}
                onChange={(roast) => onChange({ ...valeur, roast: roast || null })}
            />
        </VStack>
    );
}
