import { Banner } from '@astryxdesign/core/Banner';
import { Button } from '@astryxdesign/core/Button';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { Icon } from '@astryxdesign/core/Icon';
import { List, ListItem } from '@astryxdesign/core/List';
import { Selector } from '@astryxdesign/core/Selector';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import { Coffee } from 'lucide-react';
import { useState } from 'react';

import { resumer } from '../boissons';
import { Fenetre } from '../grains/Fenetre';
import { nomEmplacement, refusNom, type Emplacement, type RecettesTransferables } from '../profils';

type Recette = RecettesTransferables['recipes'][number];

interface Props {
    emplacement: Emplacement;
    recettes: Recette[];
    interdit: string | null;
    erreur: string | null;
    onFermer: () => void;
    onTransferer: (recette: Recette, perdus: string[]) => void;
}

/** Copie une recette de ce serveur dans un emplacement de la machine, à la place de ce qu'il contient. */
export function Transfert({ emplacement, recettes, interdit, erreur, onFermer, onTransferer }: Props) {
    const [choix, setChoix] = useState<string | undefined>(undefined);
    const vers = (r: Recette) => r.transfert.emplacements.find((e) => e.slot === emplacement.slot);
    const refusDe = (r: Recette) =>
        refusNom(r.recipe.name) ??
        (vers(r) ? null : (r.transfert.message ?? 'Ses réglages ne conviennent pas à cet emplacement.'));
    const possibles = recettes.filter((r) => refusDe(r) === null);
    const refusees = recettes.filter((r) => refusDe(r) !== null);
    const choisie = possibles.find((r) => r.recipe.id === choix);
    const perdus = (choisie && vers(choisie)?.retiresLabels) ?? [];
    const blocage = interdit ?? (choisie ? null : 'Choisir une recette.');
    return (
        <Fenetre
            titre="Transférer une recette"
            sousTitre={`Vers « ${nomEmplacement(emplacement)} », emplacement ${emplacement.slot}`}
            erreur={erreur}
            onFermer={onFermer}
            actions={
                <Button
                    label="Transférer"
                    variant="primary"
                    isDisabled={blocage !== null}
                    tooltip={blocage ?? undefined}
                    onClick={() => choisie && onTransferer(choisie, perdus)}
                />
            }
        >
            {possibles.length > 0 ? (
                <Selector
                    label="Recette"
                    placeholder="Choisir une recette…"
                    options={possibles.map((r) => ({ value: r.recipe.id, label: r.recipe.name }))}
                    value={choix}
                    onChange={(id) => id && setChoix(id)}
                    width="100%"
                />
            ) : (
                <EmptyState
                    isCompact
                    icon={<Icon icon={Coffee} size="lg" />}
                    title={recettes.length ? 'Aucune recette ne convient' : 'Aucune recette'}
                    description="Les recettes se créent sur la page Boissons."
                />
            )}
            {choisie?.beverage && <Text>{resumer(choisie.beverage, choisie.recipe.params)}</Text>}
            {perdus.length > 0 && (
                <Banner
                    status="warning"
                    title="Réglages perdus"
                    description={`Un emplacement ne garde pas : ${perdus.join(', ')}.`}
                />
            )}
            {refusees.length > 0 && (
                <VStack gap={2}>
                    <Text weight="semibold">Ne peuvent pas être transférées ici</Text>
                    <List density="compact" edge="flush">
                        {refusees.map((r) => (
                            <ListItem
                                key={r.recipe.id}
                                label={r.recipe.name || 'Sans nom'}
                                description={<Text type="supporting">{refusDe(r)}</Text>}
                            />
                        ))}
                    </List>
                </VStack>
            )}
        </Fenetre>
    );
}
