import { Button } from '@astryxdesign/core/Button';
import { HStack } from '@astryxdesign/core/HStack';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';

import { adressePhoto, differe, nomGrain, type Brouillon, type Fiche, type Grain, type Tableau } from './donnees';
import { Fenetre } from './Fenetre';
import { Formulaire } from './Formulaire';
import { Photo } from './Photo';

interface Commun {
    machine: string;
    brouillon: Brouillon;
    bornes: Tableau['bounds'];
    erreur: string | null;
    message: string | null;
    /** Pourquoi rien ne peut être écrit dans la machine, ou `null`. */
    blocage: string | null;
    onChange: (brouillon: Brouillon) => void;
    onFermer: () => void;
}

interface PropsProfil extends Commun {
    grain: Grain;
    onEcrire: () => void;
    onSupprimer: () => void;
    onVisuel: () => Promise<void>;
    onMemoriser: () => Promise<void>;
    onAffiner: () => void;
}

/** Un emplacement de la machine. Réglages et visuel partent séparément : ils ne vont pas au même endroit. */
export function EditionProfil(p: PropsProfil) {
    const { grain, brouillon, onChange } = p;
    const sansNom = brouillon.name.trim() ? null : 'Un nom est nécessaire.';
    const visuelIntact = brouillon.image === undefined && brouillon.roast === grain.roast;
    return (
        <Fenetre
            titre={`Profil ${grain.index} : ${nomGrain(grain.name)}`}
            sousTitre="Nom et réglages vont dans la machine ; photo et torréfaction restent sur ce serveur."
            erreur={p.erreur}
            message={p.message}
            onFermer={p.onFermer}
            actions={
                <>
                    <Button label="Enregistrer le visuel" isDisabled={visuelIntact} clickAction={p.onVisuel} />
                    <Button
                        label="Écrire dans la machine"
                        variant="primary"
                        isDisabled={(p.blocage ?? sansNom) !== null}
                        tooltip={p.blocage ?? sansNom ?? undefined}
                        onClick={p.onEcrire}
                    />
                </>
            }
        >
            <Formulaire valeur={brouillon} bornes={p.bornes} onChange={onChange} />
            <Photo
                valeur={brouillon}
                enregistree={adressePhoto(p.machine, grain)}
                onChange={(image) => onChange({ ...brouillon, image })}
            />
            <HStack gap={2} wrap="wrap">
                <Button label="Affiner" onClick={p.onAffiner} />
                <Button label="Mémoriser une copie" clickAction={p.onMemoriser} />
                {grain.visible !== false && (
                    <Button
                        label="Supprimer de la machine"
                        variant="destructive"
                        isDisabled={p.blocage !== null}
                        tooltip={p.blocage ?? undefined}
                        onClick={p.onSupprimer}
                    />
                )}
            </HStack>
        </Fenetre>
    );
}

interface PropsFiche extends Commun {
    fiche: Fiche;
    emplacements: { index: number; name: string | null }[];
    onEnregistrer: () => Promise<void>;
    onEcrire: (index: number) => void;
    onOublier: () => void;
}

/** Une configuration mémorisée. Ce qui part vers la machine est la fiche enregistrée, jamais la saisie. */
export function EditionFiche(p: PropsFiche) {
    const { fiche, brouillon, onChange } = p;
    const change = differe(brouillon, fiche);
    const sansNom = fiche.name.trim() ? null : 'Un nom est nécessaire.';
    const empeche = p.blocage ?? (change ? "Enregistrer d'abord les changements." : sansNom);
    return (
        <Fenetre
            titre={nomGrain(fiche.name)}
            sousTitre="Configuration gardée par ce serveur"
            erreur={p.erreur}
            message={p.message}
            onFermer={p.onFermer}
            actions={
                <>
                    <Button label="Oublier" variant="destructive" onClick={p.onOublier} />
                    <Button label="Enregistrer" variant="primary" isDisabled={!change} clickAction={p.onEnregistrer} />
                </>
            }
        >
            <Formulaire valeur={brouillon} bornes={p.bornes} onChange={onChange} />
            <Photo
                valeur={brouillon}
                enregistree={adressePhoto(p.machine, fiche)}
                onChange={(image) => onChange({ ...brouillon, image })}
            />
            <VStack gap={2}>
                <Text weight="semibold">Écrire dans la machine</Text>
                <Text color="secondary">
                    {empeche ?? "L'emplacement choisi est remplacé, après confirmation. Son visuel ne change pas."}
                </Text>
                <HStack gap={2} wrap="wrap">
                    {p.emplacements.map(({ index, name }) => (
                        <Button
                            key={index}
                            label={name ? `${index} : ${name}` : `Profil ${index}`}
                            size="sm"
                            isDisabled={empeche !== null}
                            onClick={() => p.onEcrire(index)}
                        />
                    ))}
                </HStack>
            </VStack>
        </Fenetre>
    );
}
