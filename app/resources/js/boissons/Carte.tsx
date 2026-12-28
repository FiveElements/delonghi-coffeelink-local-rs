import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Heading } from '@astryxdesign/core/Heading';
import { StackItem } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import type { ReactNode } from 'react';

import { Vitrine } from './Vitrine';

interface Props {
    nom: string;
    detail: string;
    id: number;
    icone: number | null;
    /** Pourquoi rien ne peut être préparé, s'il y a une raison. */
    blocage: string | null;
    onPreparer: () => void;
    children: ReactNode;
}

/** Une boisson ou une recette : son dessin, son nom, et de quoi la lancer. */
export function Carte({ nom, detail, id, icone, blocage, onPreparer, children }: Props) {
    return (
        <Card padding={0} height="100%">
            <VStack height="100%">
                <Vitrine id={id} icone={icone} />
                <StackItem size="fill">
                    <VStack gap={0.5} padding={3} paddingBlockEnd={0}>
                        <Heading level={3}>{nom}</Heading>
                        <Text type="supporting" color="secondary">
                            {detail}
                        </Text>
                    </VStack>
                </StackItem>
                <VStack gap={1} padding={3}>
                    <Button
                        label={`Préparer ${nom}`}
                        variant="primary"
                        width="100%"
                        isDisabled={blocage !== null}
                        tooltip={blocage ?? undefined}
                        onClick={onPreparer}
                    >
                        Préparer
                    </Button>
                    {children}
                </VStack>
            </VStack>
        </Card>
    );
}
