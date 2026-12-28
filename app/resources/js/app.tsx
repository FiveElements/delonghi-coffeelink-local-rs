import '../css/app.css';
import { InternationalizationProvider } from '@astryxdesign/core/i18n';
import frFR from '@astryxdesign/core/locales/fr-FR.generated.js';
import { Theme } from '@astryxdesign/core/theme';
import { neutralTheme } from '@astryxdesign/theme-neutral/built';
import { createInertiaApp, router } from '@inertiajs/react';

const messages = { 'fr-FR': frFR };

void createInertiaApp({
    serverHead: true,
    withApp: (app) => (
        <InternationalizationProvider locale="fr-FR" messages={messages}>
            <Theme theme={neutralTheme}>{app}</Theme>
        </InternationalizationProvider>
    ),
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
