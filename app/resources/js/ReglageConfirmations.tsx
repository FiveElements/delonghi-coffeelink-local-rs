import { Banner } from '@astryxdesign/core/Banner';
import { Heading } from '@astryxdesign/core/Heading';
import { Switch } from '@astryxdesign/core/Switch';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';

import { exigerConfirmation, useConfirmationRequise } from './confirmations';

/** Retire, ou remet, la question posée avant les deux gestes de tous les jours. */
export function ReglageConfirmations() {
    const allumer = useConfirmationRequise('power');
    const preparer = useConfirmationRequise('dispense');
    const suites = [
        !allumer && "Allumer déclenche un rinçage à l'eau chaude par la buse.",
        !preparer && 'Préparer fait couler la boisson dans la tasse.',
    ].filter((s) => s !== false);
    return (
        <VStack gap={4}>
            <VStack gap={1}>
                <Heading level={2}>Confirmations</Heading>
                <Text color="secondary">
                    Pour ce navigateur seulement. Les écritures dans la machine demandent toujours confirmation.
                </Text>
            </VStack>
            <Switch
                label="Demander avant d'allumer ou d'éteindre"
                value={allumer}
                onChange={(oui) => exigerConfirmation('power', oui)}
            />
            <Switch
                label="Demander avant de préparer une boisson"
                value={preparer}
                onChange={(oui) => exigerConfirmation('dispense', oui)}
            />
            {suites.length > 0 && (
                <Banner
                    status="warning"
                    title="Départ immédiat"
                    description={`${suites.join(' ')} Vérifier d'abord qu'un récipient est en place.`}
                />
            )}
        </VStack>
    );
}
