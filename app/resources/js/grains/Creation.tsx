import { Button } from '@astryxdesign/core/Button';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import { useState } from 'react';

import { appeler } from '../etat';
import { Choix } from './Choix';
import { decrire, TORREFACTIONS, type Brouillon, type Reglages, type Tableau } from './donnees';
import { Fenetre } from './Fenetre';
import { Formulaire } from './Formulaire';
import { ImageTorrefaction } from './Visuel';

interface Proposition extends Reglages {
    /** Le jour où ces valeurs ont été relevées chez De'Longhi. */
    releve: string;
}

const ETAPES = 3;

interface Props {
    machine: string;
    bornes: Tableau['bounds'];
    onFermer: () => void;
    /** Rejette avec la phrase du serveur s'il refuse. */
    onCreer: (brouillon: Brouillon) => Promise<void>;
}

/** Deux questions sur un café neuf, puis un premier réglage à corriger librement. */
export function Creation({ machine, bornes, onFermer, onCreer }: Props) {
    const [etape, setEtape] = useState(0);
    const [melange, setMelange] = useState(1);
    const [torrefaction, setTorrefaction] = useState(2);
    const [proposition, setProposition] = useState<Proposition | null>(null);
    const [brouillon, setBrouillon] = useState<Brouillon | null>(null);
    const [erreur, setErreur] = useState<string | null>(null);

    async function tenter(geste: () => Promise<void>) {
        setErreur(null);
        try {
            await geste();
        } catch (e) {
            setErreur((e as Error).message);
        }
    }
    const composer = () =>
        tenter(async () => {
            const corps = { melange, torrefaction };
            const p = await appeler<Proposition>('beanadapt/creation', machine, { method: 'POST', corps });
            const { grinder, temperature, aroma } = p;
            setProposition(p);
            setBrouillon({ name: brouillon?.name ?? '', grinder, temperature, aroma, roast: torrefaction });
            setEtape(2);
        });

    return (
        <Fenetre
            titre="Nouvelle configuration"
            sousTitre={`Étape ${etape + 1} sur ${ETAPES}`}
            erreur={erreur}
            onFermer={onFermer}
            actions={
                <>
                    <Button label="Retour" isDisabled={etape === 0} onClick={() => setEtape(etape - 1)} />
                    {etape === 0 && <Button label="Suivant" variant="primary" onClick={() => setEtape(1)} />}
                    {etape === 1 && <Button label="Proposer un réglage" variant="primary" clickAction={composer} />}
                    {etape === 2 && brouillon && (
                        <Button label="Créer" variant="primary" clickAction={() => tenter(() => onCreer(brouillon))} />
                    )}
                </>
            }
        >
            {etape === 0 && (
                <Choix
                    label="Mélange"
                    valeur={melange}
                    onChange={setMelange}
                    options={[
                        { valeur: 1, label: '100 % arabica' },
                        { valeur: 2, label: 'Arabica et robusta' },
                    ]}
                />
            )}
            {etape === 1 && (
                <Choix
                    label="Torréfaction"
                    valeur={torrefaction}
                    onChange={setTorrefaction}
                    options={TORREFACTIONS.map((label, i) => ({
                        valeur: i + 1,
                        label,
                        image: <ImageTorrefaction niveau={i + 1} />,
                    }))}
                />
            )}
            {etape === 2 && proposition && brouillon && (
                <VStack gap={5}>
                    <Text>
                        De'Longhi propose {decrire(proposition)} (relevé du{' '}
                        {new Date(proposition.releve).toLocaleDateString('fr-FR', { timeZone: 'UTC' })}).
                    </Text>
                    <Formulaire valeur={brouillon} bornes={bornes} onChange={setBrouillon} />
                    <Text color="secondary">
                        La configuration est gardée par ce serveur ; rien n'est envoyé à la machine. La photo s'ajoute
                        ensuite.
                    </Text>
                </VStack>
            )}
        </Fenetre>
    );
}
