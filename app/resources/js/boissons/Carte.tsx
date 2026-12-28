import { AspectRatio } from '@astryxdesign/core/AspectRatio';
import { Button } from '@astryxdesign/core/Button';
import { Card } from '@astryxdesign/core/Card';
import { Center } from '@astryxdesign/core/Center';
import { Heading } from '@astryxdesign/core/Heading';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import type { ReactNode } from 'react';

import { dessin } from '../boissons';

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
    const image = dessin(id, icone);
    return (
        <Card padding={3} height="100%">
            <VStack gap={3} height="100%" vAlign="between">
                <VStack gap={2}>
                    <AspectRatio ratio={4 / 3} fit="contain">
                        {image ? (
                            <img src={image} alt="" loading="lazy" />
                        ) : (
                            <Center>
                                <Text type="display-3" color="secondary">
                                    {nom.slice(0, 2).toUpperCase()}
                                </Text>
                            </Center>
                        )}
                    </AspectRatio>
                    <VStack gap={0.5}>
                        <Heading level={3}>{nom}</Heading>
                        <Text type="supporting" color="secondary">
                            {detail}
                        </Text>
                    </VStack>
                </VStack>
                <VStack gap={2}>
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
