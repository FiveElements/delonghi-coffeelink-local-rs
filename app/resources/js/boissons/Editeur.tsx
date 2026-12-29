import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { CheckboxInput } from '@astryxdesign/core/CheckboxInput';
import { Collapsible } from '@astryxdesign/core/Collapsible';
import { Dialog, DialogHeader } from '@astryxdesign/core/Dialog';
import { HStack } from '@astryxdesign/core/HStack';
import { Layout, LayoutContent, LayoutFooter } from '@astryxdesign/core/Layout';
import { NumberInput } from '@astryxdesign/core/NumberInput';
import { Slider } from '@astryxdesign/core/Slider';
import { StackItem } from '@astryxdesign/core/Stack';
import { Switch } from '@astryxdesign/core/Switch';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { VStack } from '@astryxdesign/core/VStack';
import { useState, type ReactNode } from 'react';

import {
    bornes,
    estAbsent,
    INGREDIENTS,
    valeurAbsente,
    valeurDepart,
    valeurUsine,
    type Boisson,
    type Borne,
    type Reglage,
} from '../boissons';
import { raison } from '../etat';

interface PropsCurseur {
    borne: Borne;
    valeur: number;
    onChange: (v: number) => void;
    /** La saisie est illisible, ou ne l'est plus : la valeur gardée n'est pas celle à l'écran. */
    onRejet: (rejetee: boolean) => void;
}

function Curseur({ borne, valeur, onChange, onRejet }: PropsCurseur) {
    const { min, max, unit } = borne;
    const label = unit === 'ml' ? `${borne.label} (ml)` : borne.label;
    if (min === 0 && max === 1) {
        return <Switch label={label} value={valeur === 1} onChange={(oui) => onChange(oui ? 1 : 0)} />;
    }
    const usine = valeurUsine(borne);
    const aide = `De ${min} à ${max}${usine === undefined ? '' : `, usine ${usine}`}`;
    return (
        <HStack gap={3} vAlign="end">
            <StackItem size="fill">
                <Slider
                    label={label}
                    description={aide}
                    min={min}
                    max={max}
                    value={valeur}
                    onChange={(v: number) => onChange(v)}
                    valueDisplay="none"
                    width="100%"
                />
            </StackItem>
            <NumberInput
                label={`${label}, valeur exacte`}
                isLabelHidden
                isIntegerOnly
                isWheelEnabled={false}
                min={min}
                max={max}
                value={valeur}
                onChange={onChange}
                onEntryErrorChange={(e) => onRejet(e !== null)}
                width={88}
            />
        </HStack>
    );
}

interface Props {
    boisson: Boisson;
    /** Les valeurs de départ d'une recette ; celles du profil sinon. */
    initial?: Reglage[];
    /** Le nom d'une recette existante. */
    nomRecette?: string;
    /** « Profil 2 », « Alix »… */
    profil: string;
    blocage: string | null;
    onFermer: () => void;
    onPreparer?: (reglages: Reglage[]) => void;
    /** Rejette avec la raison si la recette est refusée. */
    onEnregistrer?: (nom: string, reglages: Reglage[]) => Promise<void>;
    /** Garde ces réglages dans la machine, pour ce profil. */
    onEcrire?: (reglages: Reglage[]) => void;
    /** Le refus du dernier geste : ce dialogue recouvre celui de la page. */
    refus: string | null;
    /** L'arrêt, quand il y a quelque chose à arrêter : la page a le sien, recouvert lui aussi. */
    arret?: ReactNode;
}

/** Règle une boisson dans les bornes que la machine a données, pour la préparer ou en faire une recette. */
export function Editeur({
    boisson,
    initial,
    nomRecette,
    profil,
    blocage,
    onFermer,
    onPreparer,
    onEnregistrer,
    onEcrire,
    refus,
    arret,
}: Props) {
    const toutes = bornes(boisson);
    const [valeurs, setValeurs] = useState<Record<number, number>>(() =>
        Object.fromEntries(
            toutes.map((b) => {
                const v = initial?.find((r) => r.id === b.id)?.value;
                return [b.id, v !== undefined && v >= b.min && v <= b.max ? v : valeurDepart(boisson, b)];
            }),
        ),
    );
    const [absents, setAbsents] = useState<number[]>(() => {
        const depart = initial ?? boisson.values?.params.map((p) => ({ id: p.id, value: p.value ?? 0 })) ?? [];
        return boisson.composable ? INGREDIENTS.map((i) => i.quantite).filter((q) => estAbsent(depart, q)) : [];
    });
    const [nom, setNom] = useState(nomRecette ?? '');
    const [rejets, setRejets] = useState<number[]>([]);
    const [envoi, setEnvoi] = useState(false);
    const [echec, setEchec] = useState<string | null>(null);

    const ingredientDe = (id: number) => INGREDIENTS.find((i) => i.quantite === id || i.options.some((o) => o === id));
    const estRetire = (id: number) => absents.includes(ingredientDe(id)?.quantite ?? -1);
    // La machine a pu donner une borne de plus depuis l'ouverture.
    const valeur = (b: Borne) => valeurs[b.id] ?? valeurDepart(boisson, b);
    const reglages = toutes.map((b) => ({
        id: b.id,
        value: (estRetire(b.id) ? valeurAbsente(boisson, b.id) : undefined) ?? valeur(b),
    }));
    // Une valeur unique n'est pas un choix : elle part quand même avec les autres.
    const reglables = toutes.filter((b) => b.max > b.min && !estRetire(b.id));
    const courants = reglables.filter((b) => b.kind === 'user');
    const avances = reglables.filter((b) => b.kind !== 'user');
    const ingredients = INGREDIENTS.filter((i) => toutes.some((b) => b.id === i.quantite));
    const vide = boisson.composable && ingredients.every((i) => absents.includes(i.quantite));

    const incomplet = !toutes.length || vide || rejets.length > 0;
    const raisonBlocage = blocage ?? (rejets.length ? "Corriger d'abord la valeur refusée." : undefined);

    const curseur = (b: Borne) => (
        <Curseur
            key={b.id}
            borne={b}
            valeur={valeur(b)}
            onChange={(v) => setValeurs((avant) => ({ ...avant, [b.id]: v }))}
            onRejet={(rejetee) =>
                setRejets((avant) => [...avant.filter((id) => id !== b.id), ...(rejetee ? [b.id] : [])])
            }
        />
    );

    async function enregistrer() {
        setEnvoi(true);
        setEchec(null);
        try {
            await onEnregistrer?.(nom.trim(), reglages);
        } catch (e) {
            setEchec(raison(e));
        } finally {
            setEnvoi(false);
        }
    }

    return (
        <Dialog isOpen onOpenChange={onFermer} purpose="form" width={560} maxHeight="90dvh">
            <Layout
                header={<DialogHeader title={nomRecette ?? boisson.label} subtitle={profil} onOpenChange={onFermer} />}
                content={
                    <LayoutContent>
                        <VStack gap={5}>
                            {arret}
                            {toutes.length === 0 && (
                                <Banner
                                    status="warning"
                                    title="Réglages inconnus"
                                    description="La machine n'a pas encore donné les bornes de cette boisson : la relire d'abord."
                                />
                            )}
                            {boisson.composable && (
                                <VStack gap={2}>
                                    <Text weight="semibold">Ingrédients</Text>
                                    {ingredients.map((i) => (
                                        <CheckboxInput
                                            key={i.quantite}
                                            label={i.nom}
                                            value={!absents.includes(i.quantite)}
                                            onChange={(present) =>
                                                setAbsents((avant) =>
                                                    present
                                                        ? avant.filter((q) => q !== i.quantite)
                                                        : [...avant, i.quantite],
                                                )
                                            }
                                        />
                                    ))}
                                </VStack>
                            )}
                            {vide && <Banner status="warning" title="Choisir au moins un ingrédient." />}
                            {courants.map(curseur)}
                            {avances.length > 0 && (
                                <Collapsible trigger="Réglages avancés" defaultIsOpen={false}>
                                    <VStack gap={5}>{avances.map(curseur)}</VStack>
                                </Collapsible>
                            )}
                            {onEnregistrer && toutes.length > 0 && (
                                <TextInput
                                    label="Nom de la recette"
                                    description="Pour garder ces réglages sur ce serveur. La machine n'est pas modifiée."
                                    value={nom}
                                    onChange={setNom}
                                    width="100%"
                                />
                            )}
                        </VStack>
                    </LayoutContent>
                }
                footer={
                    <LayoutFooter>
                        <VStack gap={3}>
                            {echec && (
                                <Banner
                                    role="alert"
                                    status="error"
                                    title="Recette non enregistrée"
                                    description={echec}
                                />
                            )}
                            {refus && (
                                <Banner role="alert" status="error" title="Demande refusée" description={refus} />
                            )}
                            <HStack gap={2} hAlign="end" wrap="wrap">
                                {onEnregistrer && (
                                    <Button
                                        label={nomRecette === undefined ? 'Enregistrer la recette' : 'Enregistrer'}
                                        isLoading={envoi}
                                        isDisabled={!nom.trim() || incomplet}
                                        tooltip={rejets.length ? "Corriger d'abord la valeur refusée." : undefined}
                                        onClick={() => void enregistrer()}
                                    />
                                )}
                                {onEcrire && (
                                    <Button
                                        label="Écrire dans la machine"
                                        variant="primary"
                                        isDisabled={blocage !== null || incomplet}
                                        tooltip={raisonBlocage}
                                        onClick={() => onEcrire(reglages)}
                                    />
                                )}
                                {onPreparer && (
                                    <Button
                                        label="Préparer"
                                        variant="primary"
                                        isDisabled={blocage !== null || incomplet}
                                        tooltip={raisonBlocage}
                                        onClick={() => onPreparer(reglages)}
                                    />
                                )}
                            </HStack>
                        </VStack>
                    </LayoutFooter>
                }
            />
        </Dialog>
    );
}
