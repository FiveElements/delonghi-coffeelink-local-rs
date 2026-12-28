import { Button } from '@astryxdesign/core/Button';
import { HStack } from '@astryxdesign/core/HStack';
import { Icon } from '@astryxdesign/core/Icon';
import { Text } from '@astryxdesign/core/Text';
import { Copy } from 'lucide-react';
import { useState } from 'react';

import { tsv } from './donnees';

/** Hors HTTPS et localhost, le navigateur n'offre que l'ancienne commande de copie. */
async function copier(texte: string): Promise<boolean> {
    try {
        await navigator.clipboard.writeText(texte);
        return true;
    } catch {
        const champ = document.createElement('textarea');
        champ.value = texte;
        champ.readOnly = true;
        // Il doit être rendu pour être sélectionnable, sans faire défiler la page.
        champ.style.position = 'fixed';
        champ.style.opacity = '0';
        document.body.append(champ);
        champ.select();
        // oxlint-disable-next-line typescript/no-deprecated -- seule voie en HTTP simple
        const copie = document.execCommand('copy');
        champ.remove();
        return copie;
    }
}

interface Props {
    label: string;
    /** L'en-tête, puis les lignes affichées. */
    lignes: (string | number)[][];
}

export function Copier({ label, lignes }: Props) {
    const [resultat, setResultat] = useState<string | null>(null);

    async function cliquer() {
        const copie = await copier(tsv(lignes));
        setResultat(copie ? `${lignes.length - 1} ligne(s) copiée(s)` : 'Copie refusée par le navigateur');
    }

    return (
        <HStack gap={2} vAlign="center" wrap="wrap">
            {resultat && (
                <Text color="secondary" role="status">
                    {resultat}
                </Text>
            )}
            <Button
                label={label}
                icon={<Icon icon={Copy} />}
                variant="secondary"
                size="sm"
                onClick={() => void cliquer()}
            >
                Copier
            </Button>
        </HStack>
    );
}
