import '../css/app.css';
import { InternationalizationProvider } from '@astryxdesign/core/i18n';
import frFR from '@astryxdesign/core/locales/fr-FR.generated.js';
import { Theme } from '@astryxdesign/core/theme';
import { createInertiaApp, router } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { coffeelinkTheme } from '../theme/genere/coffeelink.js';
import { useApparence } from './apparence';

const messages = { 'fr-FR': frFR };

function Habillage({ children }: { children: ReactNode }) {
    return (
        <Theme theme={coffeelinkTheme} mode={useApparence()}>
            {children}
        </Theme>
    );
}

void createInertiaApp({
    serverHead: true,
    withApp: (app) => (
        <InternationalizationProvider locale="fr-FR" messages={messages}>
            <Habillage>{app}</Habillage>
        </InternationalizationProvider>
    ),
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
