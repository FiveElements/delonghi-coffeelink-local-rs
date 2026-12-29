import { Banner } from '@astryxdesign/core/Banner';
import { VStack } from '@astryxdesign/core/VStack';
import type { CSSProperties } from 'react';

/** Reste sous les yeux quand la page défile. */
export const EN_VUE: CSSProperties = {
    position: 'sticky',
    insetBlockStart: 0,
    zIndex: 1,
    // Déborde un peu : rien de ce qui défile ne dépasse sur les côtés.
    marginInline: 'calc(var(--spacing-1) * -1)',
    background: 'var(--color-background-surface)',
};

/** Un geste refusé : annoncé, et visible même si le bouton est loin du haut de la page. */
export function Refus({ titre = 'Demande refusée', raison }: { titre?: string; raison: string | null }) {
    if (!raison) return null;
    return (
        <VStack style={EN_VUE} paddingInline={1} paddingBlock={2}>
            <Banner role="alert" status="error" title={titre} description={raison} isDismissable />
        </VStack>
    );
}
