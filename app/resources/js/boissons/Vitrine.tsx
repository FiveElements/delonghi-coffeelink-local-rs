import { AspectRatio } from '@astryxdesign/core/AspectRatio';
import { Center } from '@astryxdesign/core/Center';
import { Icon } from '@astryxdesign/core/Icon';
import { VStack } from '@astryxdesign/core/VStack';
import { Coffee } from 'lucide-react';
import type { CSSProperties } from 'react';

import { dessin } from '../boissons';

/** Le céladon fait ressortir le brun du café et le verre. */
const FOND: CSSProperties = { background: 'var(--color-background-muted)' };

const SANS_DESSIN: CSSProperties = { width: 'var(--spacing-10)', height: 'var(--spacing-10)' };

interface Props {
    /** La boisson, ou `null` si on ne sait pas laquelle. */
    id: number | null;
    icone: number | null;
    ratio?: number;
}

/** Le dessin d'une boisson, décoratif : son nom est toujours écrit à côté. */
export function Vitrine({ id, icone, ratio = 1.15 }: Props) {
    const image = id === null ? null : dessin(id, icone);
    return (
        <VStack padding={2} style={FOND}>
            <AspectRatio ratio={ratio} fit="contain">
                {image ? (
                    <img src={image} alt="" loading="lazy" />
                ) : (
                    <Center>
                        <Icon icon={Coffee} color="accent" style={SANS_DESSIN} />
                    </Center>
                )}
            </AspectRatio>
        </VStack>
    );
}
