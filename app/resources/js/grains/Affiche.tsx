import { Card } from '@astryxdesign/core/Card';
import { Heading } from '@astryxdesign/core/Heading';
import { HStack } from '@astryxdesign/core/HStack';
import { StackItem } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import type { ReactNode } from 'react';

import { decrire, nomGrain, type Fiche, type Grain } from './donnees';
import { Visuel } from './Visuel';

interface Props {
    objet: Grain | Fiche;
    photo: string | null;
    repere?: string;
    marques?: ReactNode;
    actions: ReactNode;
}

/** Un café : son paquet, son nom, ses réglages, et ce qu'on peut en faire. */
export function Affiche({ objet, photo, repere, marques, actions }: Props) {
    const nom = nomGrain(objet.name);
    const reglages = decrire(objet);
    return (
        <Card>
            <HStack gap={4} vAlign="start">
                <StackItem>
                    <VStack width={96}>
                        <Visuel nom={nom} photo={photo} torrefaction={objet.roast} />
                    </VStack>
                </StackItem>
                <StackItem size="fill">
                    <VStack gap={3}>
                        <VStack gap={1}>
                            <Heading level={3}>{nom}</Heading>
                            <Text color="secondary">
                                {repere ? `${repere} : ${reglages}` : reglages[0].toUpperCase() + reglages.slice(1)}
                            </Text>
                        </VStack>
                        {marques}
                        <HStack gap={2} wrap="wrap">
                            {actions}
                        </HStack>
                    </VStack>
                </StackItem>
            </HStack>
        </Card>
    );
}
