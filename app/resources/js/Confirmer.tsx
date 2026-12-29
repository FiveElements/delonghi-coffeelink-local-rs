import { AlertDialog } from '@astryxdesign/core/AlertDialog';

import type { Actions } from './actions';

/** La question posée avant toute écriture. */
export function Confirmer({ demande, demander, envoi, agir }: Actions) {
    if (!demande) return null;
    return (
        <AlertDialog
            isOpen
            onOpenChange={(ouvert) => !ouvert && !envoi && demander(null)}
            title={demande.titre}
            description={demande.description}
            cancelLabel="Annuler"
            actionLabel={demande.action}
            actionVariant="primary"
            isActionLoading={envoi}
            onAction={() => void agir(demande.confirmer)}
        />
    );
}
