import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { NumberInput } from '@astryxdesign/core/NumberInput';
import { Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import { useState } from 'react';

import { appeler } from '../etat';
import { Choix } from './Choix';
import { LIBELLES, nomGrain, REGLAGES, type Grain, type Mesure, type Reglages } from './donnees';
import { Fenetre } from './Fenetre';
import { ImageCrema } from './Visuel';

interface Proposition extends Reglages {
    deltas: Reglages;
    changed: boolean;
    notes: string[];
}

const NOTES: Record<string, string> = {
    grinderFiner: "Écoulement trop rapide : la mouture est affinée d'un cran.",
    grinderCoarser: "Écoulement trop lent : la mouture est élargie d'un cran.",
    tasteIgnored: "Le goût est ignoré : il faut d'abord corriger l'écoulement.",
    grinderClamped: "La mouture est à sa borne : l'ajustement a été limité.",
    aromaClamped: "L'arôme est à sa borne : l'ajustement a été limité.",
    temperatureClamped: "La température est à la borne de prudence : l'ajustement a été limité.",
};

const COLONNES = [
    { key: 'reglage', header: 'Réglage' },
    { key: 'actuel', header: 'Actuel' },
    { key: 'ecart', header: 'Écart' },
    { key: 'propose', header: 'Proposé' },
];

const ETAPES = 4;

interface Props {
    machine: string;
    grain: Grain;
    /** Vide pour un profil inactif : la mesure ne décrit que la dernière tasse. */
    mesure: Mesure | null;
    onFermer: () => void;
    onReprendre: (reglages: Reglages) => void;
}

/** Trois questions sur la dernière tasse, puis ce que la règle propose. N'écrit rien. */
export function Affinage({ machine, grain, mesure, onFermer, onReprendre }: Props) {
    const [etape, setEtape] = useState(0);
    const [ecoulement, setEcoulement] = useState(mesure?.ecoulementS ?? 15);
    const [crema, setCrema] = useState(2);
    const [gout, setGout] = useState(2);
    const [proposition, setProposition] = useState<Proposition | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);

    async function calculer() {
        setErreur(null);
        const { grinder, temperature, aroma } = grain;
        const corps = { grinder, temperature, aroma, flowTime: ecoulement, crema, taste: gout };
        try {
            setProposition(await appeler<Proposition>('beanadapt/simulate', machine, { method: 'POST', corps }));
            setEtape(3);
        } catch (e) {
            setErreur((e as Error).message);
        }
    }
    const correct = ecoulement >= 10 && ecoulement < 20;

    return (
        <Fenetre
            titre={`Affiner « ${nomGrain(grain.name)} »`}
            sousTitre={`Étape ${etape + 1} sur ${ETAPES}`}
            erreur={erreur}
            onFermer={onFermer}
            actions={
                <>
                    <Button label="Retour" isDisabled={etape === 0} onClick={() => setEtape(etape - 1)} />
                    {etape < 2 && <Button label="Suivant" variant="primary" onClick={() => setEtape(etape + 1)} />}
                    {etape === 2 && <Button label="Calculer" variant="primary" clickAction={calculer} />}
                    {etape === 3 && proposition && (
                        <Button
                            label={proposition.changed ? 'Reprendre ces valeurs' : 'Rien à changer'}
                            variant="primary"
                            isDisabled={!proposition.changed}
                            onClick={() => onReprendre(proposition)}
                        />
                    )}
                </>
            }
        >
            {etape === 0 && (
                <VStack gap={4}>
                    {mesure === null ? (
                        <Banner
                            status="info"
                            title="Durée à saisir"
                            description="La machine ne mesure que la dernière tasse, donc le profil actif, qui n'est pas celui-ci."
                        />
                    ) : mesure.ecoulementS === null ? (
                        <Banner
                            status="info"
                            title="Aucune mesure lue"
                            description="Lire la liste des profils relève aussi la mesure ; sinon, chronométrer l'écoulement et saisir la durée."
                        />
                    ) : (
                        <Text>La machine a mesuré {mesure.ecoulementS} s sur le dernier espresso.</Text>
                    )}
                    {mesure?.permis === false && (
                        <Banner
                            status="warning"
                            title={`${mesure.espressos} espresso(s) depuis le dernier réglage, sur ${mesure.seuil} conseillés`}
                            description="Sur si peu de tasses, la mesure dit surtout comment la meule démarre."
                        />
                    )}
                    <NumberInput
                        label="Temps d'écoulement"
                        units="s"
                        min={0}
                        max={120}
                        value={ecoulement}
                        onChange={setEcoulement}
                    />
                </VStack>
            )}
            {etape === 1 && (
                <Choix
                    label="Aspect de la crema"
                    valeur={crema}
                    onChange={setCrema}
                    options={['Claire', 'Foncée', 'Absente'].map((label, i) => ({
                        valeur: i + 1,
                        label,
                        image: <ImageCrema reponse={i + 1} />,
                    }))}
                />
            )}
            {etape === 2 && (
                <VStack gap={4}>
                    <Choix
                        label="Goût"
                        valeur={gout}
                        onChange={setGout}
                        options={['Trop léger', 'Équilibré', 'Trop fort'].map((label, i) => ({ valeur: i + 1, label }))}
                    />
                    <Text color="secondary">
                        {correct
                            ? 'Écoulement correct (de 10 à 20 s) : le goût sera pris en compte.'
                            : 'Écoulement hors de 10 à 20 s : la mouture sera corrigée, et le goût ignoré.'}
                    </Text>
                </VStack>
            )}
            {etape === 3 && proposition && (
                <VStack gap={4}>
                    <Table
                        density="compact"
                        idKey="reglage"
                        columns={COLONNES}
                        data={REGLAGES.map((cle) => ({
                            reglage: LIBELLES[cle],
                            actuel: grain[cle],
                            ecart:
                                proposition.deltas[cle] > 0 ? `+${proposition.deltas[cle]}` : proposition.deltas[cle],
                            propose: proposition[cle],
                        }))}
                    />
                    {proposition.notes.map((note) => NOTES[note] && <Text key={note}>{NOTES[note]}</Text>)}
                    <Text color="secondary">
                        Reprendre ces valeurs ouvre le profil : rien n'est écrit dans la machine avant confirmation.
                    </Text>
                </VStack>
            )}
        </Fenetre>
    );
}
