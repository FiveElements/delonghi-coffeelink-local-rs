import { Banner } from '@astryxdesign/core/Banner';
import { Dialog, DialogHeader } from '@astryxdesign/core/Dialog';
import { HStack } from '@astryxdesign/core/HStack';
import { Layout, LayoutContent, LayoutFooter } from '@astryxdesign/core/Layout';
import { VStack } from '@astryxdesign/core/VStack';
import type { ReactNode } from 'react';

interface Props {
    titre: string;
    sousTitre?: string;
    erreur: string | null;
    /** Ce qui vient d'aboutir sans fermer la fenêtre. */
    message?: string | null;
    onFermer: () => void;
    children: ReactNode;
    actions: ReactNode;
}

/** Un clic à côté ne jette pas une saisie : seuls Échap et la croix ferment. */
export function Fenetre({ titre, sousTitre, erreur, message, onFermer, children, actions }: Props) {
    return (
        <Dialog isOpen onOpenChange={(ouvert) => !ouvert && onFermer()} purpose="form" width={560} maxHeight="90dvh">
            <Layout
                padding={4}
                defaultHasDividers
                header={<DialogHeader title={titre} subtitle={sousTitre} onOpenChange={onFermer} />}
                content={
                    <LayoutContent>
                        <VStack gap={5}>{children}</VStack>
                    </LayoutContent>
                }
                footer={
                    <LayoutFooter>
                        <VStack gap={3}>
                            {erreur && (
                                <Banner role="alert" status="error" title="Action refusée" description={erreur} />
                            )}
                            {message && <Banner role="status" status="success" title={message} />}
                            <HStack gap={2} hAlign="end" wrap="wrap">
                                {actions}
                            </HStack>
                        </VStack>
                    </LayoutFooter>
                }
            />
        </Dialog>
    );
}
