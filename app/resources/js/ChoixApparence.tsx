import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';

import { choisirApparence, useApparence } from './apparence';

/** Clair, sombre, ou comme l'appareil : pour ce navigateur seulement. */
export function ChoixApparence() {
    return (
        <SegmentedControl
            label="Apparence"
            layout="fill"
            value={useApparence()}
            onChange={(choix) => choisirApparence(choix === 'light' || choix === 'dark' ? choix : 'system')}
        >
            <SegmentedControlItem value="system" label="Auto" />
            <SegmentedControlItem value="light" label="Clair" />
            <SegmentedControlItem value="dark" label="Sombre" />
        </SegmentedControl>
    );
}
