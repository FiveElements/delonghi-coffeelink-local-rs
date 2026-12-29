import { Button } from '@astryxdesign/core/Button';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { List, ListItem } from '@astryxdesign/core/List';
import { ArrowDown, ArrowUp } from 'lucide-react';
import { useState } from 'react';

import { Fenetre } from '../grains/Fenetre';
import { deplacer, favorites, nomFavorite, nomProfil, type Profil } from '../profils';

interface Props {
    profil: Profil;
    interdit: string | null;
    erreur: string | null;
    onFermer: () => void;
    onEcrire: (ids: number[]) => void;
}

/** L'ordre des boissons sur l'écran de la machine. Rien ne part avant « Écrire ». */
export function Ordre({ profil, interdit, erreur, onFermer, onEcrire }: Props) {
    const lu = favorites(profil);
    const [ordre, setOrdre] = useState(lu);
    const inchange = ordre.every((f, i) => f.id === lu[i]?.id);
    const blocage = interdit ?? (inchange ? "L'ordre n'a pas changé." : null);
    return (
        <Fenetre
            titre="Ordre des boissons"
            sousTitre={nomProfil(profil)}
            erreur={erreur}
            onFermer={onFermer}
            actions={
                <>
                    <Button label="Revenir à l'ordre lu" isDisabled={inchange} onClick={() => setOrdre(lu)} />
                    <Button
                        label="Écrire l'ordre"
                        variant="primary"
                        isDisabled={blocage !== null}
                        tooltip={blocage ?? undefined}
                        onClick={() => onEcrire(ordre.map((f) => f.id))}
                    />
                </>
            }
        >
            <List listStyle="decimal" density="compact" hasDividers>
                {ordre.map((f, i) => (
                    <ListItem
                        key={f.id}
                        label={nomFavorite(f)}
                        endContent={
                            <HStack gap={1}>
                                <Button
                                    label={`Monter ${nomFavorite(f)}`}
                                    size="sm"
                                    isDisabled={i === 0}
                                    onClick={() => setOrdre(deplacer(ordre, i, -1))}
                                    isIconOnly
                                    icon={<Icon icon={ArrowUp} />}
                                />
                                <Button
                                    label={`Descendre ${nomFavorite(f)}`}
                                    size="sm"
                                    isDisabled={i === ordre.length - 1}
                                    onClick={() => setOrdre(deplacer(ordre, i, 1))}
                                    isIconOnly
                                    icon={<Icon icon={ArrowDown} />}
                                />
                            </HStack>
                        }
                    />
                ))}
            </List>
        </Fenetre>
    );
}
