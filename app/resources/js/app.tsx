import '../css/app.css';
import { InternationalizationProvider } from '@astryxdesign/core/i18n';
import frFR from '@astryxdesign/core/locales/fr-FR.generated.js';
import { Theme } from '@astryxdesign/core/theme';
import { createInertiaApp, router } from '@inertiajs/react';

import { coffeelinkTheme } from '../theme/genere/coffeelink.js';

const messages = { 'fr-FR': frFR };

void createInertiaApp({
    serverHead: true,
    withApp: (app) => (
        <InternationalizationProvider locale="fr-FR" messages={messages}>
            <Theme theme={coffeelinkTheme}>{app}</Theme>
        </InternationalizationProvider>
    ),
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
