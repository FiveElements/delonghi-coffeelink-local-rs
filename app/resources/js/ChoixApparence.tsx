import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';

import { choisirApparence, useApparence, type Apparence } from './apparence';

/** Clair, sombre, ou comme l'appareil : pour ce navigateur seulement. */
export function ChoixApparence() {
    return (
        <SegmentedControl
            label="Apparence"
            layout="fill"
            value={useApparence()}
            onChange={(choix) => choisirApparence(choix as Apparence)}
        >
            <SegmentedControlItem value="system" label="Auto" />
            <SegmentedControlItem value="light" label="Clair" />
            <SegmentedControlItem value="dark" label="Sombre" />
        </SegmentedControl>
    );
}
