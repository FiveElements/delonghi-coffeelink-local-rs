import { Button } from '@astryxdesign/core/Button';
import { NumberInput } from '@astryxdesign/core/NumberInput';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useState } from 'react';

import { dessin } from '../boissons';
import { Fenetre } from '../grains/Fenetre';
import { NOM_MAX, refusNom } from '../profils';

export interface Nomme {
    kind: 'profile' | 'custom';
    index: number;
    /** « Profil 2 », « Emplacement 3 ». */
    quoi: string;
    nom: string;
    icone: number;
}

interface Props {
    cible: Nomme;
    interdit: string | null;
    erreur: string | null;
    onFermer: () => void;
    onEcrire: (nom: string, icone: number) => void;
}

/** Le nom et le dessin partent ensemble : la machine les garde dans la même entrée. */
export function Nommage({ cible, interdit, erreur, onFermer, onEcrire }: Props) {
    const [nom, setNom] = useState(cible.nom);
    const [icone, setIcone] = useState(cible.icone);
    const [rejetee, setRejetee] = useState(false);
    const refus = refusNom(nom);
    const inconnu = cible.kind === 'custom' && dessin(cible.index, icone) === null;
    const blocage = interdit ?? refus ?? (rejetee ? "Corriger d'abord le numéro du dessin." : null);
    return (
        <Fenetre
            titre={`Renommer « ${cible.nom || cible.quoi} »`}
            sousTitre={cible.quoi}
            erreur={erreur}
            onFermer={onFermer}
            actions={
                <Button
                    label="Écrire dans la machine"
                    variant="primary"
                    isDisabled={blocage !== null}
                    tooltip={blocage ?? undefined}
                    onClick={() => onEcrire(nom.trim(), icone)}
                />
            }
        >
            <TextInput
                label="Nom"
                description={`${NOM_MAX} caractères au plus`}
                value={nom}
                onChange={setNom}
                status={refus && nom ? { type: 'error', message: refus } : undefined}
                width="100%"
            />
            <NumberInput
                label="Numéro du dessin"
                description={
                    inconnu
                        ? "Cette interface n'a pas d'image pour ce numéro."
                        : 'Un numéro du jeu de dessins de la machine. Sans changement, le dessin actuel est gardé.'
                }
                isIntegerOnly
                isWheelEnabled={false}
                min={0}
                max={255}
                value={icone}
                onChange={setIcone}
                onEntryErrorChange={(e) => setRejetee(e !== null)}
                width="100%"
            />
        </Fenetre>
    );
}
