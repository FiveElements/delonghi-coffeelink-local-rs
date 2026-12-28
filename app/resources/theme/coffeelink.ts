import { defineTheme } from '@astryxdesign/core/theme';
import { neutralTheme } from '@astryxdesign/theme-neutral';

/**
 * Le thème de l'application, défini ici et nulle part ailleurs : « tôle émaillée ».
 *
 * Un vert émail pour ce qui lance et ce qui est choisi, un rouge cerise réservé à l'arrêt, des fonds
 * céladon sur lesquels ressort le brun des cafés. Chaque couleur est une paire [clair, sombre].
 * Après une modification : `npm run theme`, puis regarder les deux modes. Règles : DESIGN.md.
 */
const email = ['#015d43', '#87d0b1'] as const;
const surEmail = ['#ffffff', '#041b12'] as const;
const texte = ['#0f2019', '#ecf4f0'] as const;
const texteDiscret = ['#41554c', '#afbfb8'] as const;
const celadon = ['#d7ece2', '#243930'] as const;
const cerise = ['#c2152f', '#ff7e7d'] as const;

const REPLI = '"Segoe UI", system-ui, -apple-system, Roboto, sans-serif';

export const coffeelinkTheme = defineTheme({
    name: 'coffeelink',
    extends: neutralTheme,
    typography: {
        scale: { base: 15, ratio: 1.2 },
        body: { family: 'Barlow', fallbacks: REPLI },
        // Plus étroite : « Cappuccino doppio+ » tient dans une demi-largeur de téléphone.
        heading: {
            family: 'Barlow Semi Condensed',
            fallbacks: REPLI,
            weights: { 1: 'bold', 2: 'semibold', 3: 'semibold', 4: 'semibold' },
        },
    },
    motion: { fast: 125, medium: 220, slow: 500, ratio: 0.75 },
    adaptations: {
        rules: [
            {
                // Au doigt, debout devant la machine : texte et cibles plus grands.
                when: { pointer: 'coarse', width: { below: 'lg' } },
                value: {
                    typography: { scale: { base: 17, ratio: 1.17 } },
                    tokens: {
                        '--size-element-sm': '2.5rem',
                        '--size-element-md': '2.75rem',
                        '--size-element-lg': '3.25rem',
                    },
                },
            },
        ],
    },
    tokens: {
        '--color-background-body': ['#e2efe9', '#0a130f'],
        '--color-background-surface': ['#f6fbf8', '#111c17'],
        '--color-background-card': ['#ffffff', '#1a2721'],
        '--color-background-popover': ['#ffffff', '#1f2c26'],
        '--color-background-muted': [...celadon],

        '--color-text-primary': [...texte],
        '--color-text-secondary': [...texteDiscret],
        '--color-text-disabled': ['#87968f', '#596761'],
        '--color-text-accent': [...email],
        '--color-text-error': ['#b00727', '#ffa09c'],
        '--color-icon-primary': [...texte],
        '--color-icon-secondary': ['#4e635a', '#a2b3ab'],
        '--color-icon-disabled': ['#87968f', '#596761'],
        '--color-icon-accent': [...email],

        '--color-accent': [...email],
        '--color-on-accent': [...surEmail],
        '--color-accent-muted': ['#c1ebd8', '#1a4a38'],

        // Prête, réussi : la même teinte que ce qui lance.
        '--color-success': [...email],
        '--color-on-success': [...surEmail],
        '--color-success-muted': ['#c1ebd8', '#1a4a38'],
        '--color-on-success-muted': ['#01402d', '#caf3e0'],
        '--color-error': [...cerise],
        '--color-on-error': ['#ffffff', '#290b0b'],
        '--color-error-muted': ['#fedbda', '#642627'],
        '--color-on-error-muted': ['#7c111d', '#fedbda'],

        // Une information n'est ni un lancement ni une alerte : un bleu-gris qui reste en retrait.
        '--color-info-muted': ['#cbebf3', '#1b4049'],
        '--color-on-info-muted': ['#043f4d', '#d2edf4'],
        '--color-background-green': ['#c1ebd8', '#1a4a38'],
        '--color-text-green': ['#01402d', '#caf3e0'],

        '--color-overlay': ['#0f201980', '#00000099'],
        '--color-border': ['#0f20191f', '#ecf4f01f'],
        '--color-border-emphasized': ['#bcccc4', '#41554c'],
        '--color-border-control': ['#73857d', '#768c82'],
        '--color-track': ['#c3d7cd', '#3e5349'],
        '--color-skeleton': [...celadon],
        '--color-neutral': ['#0f201914', '#ecf4f01f'],

        '--radius-inner': '0.375rem',
        '--radius-element': '0.625rem',
        '--radius-container': '1rem',
    },
    components: {
        button: {
            base: { fontWeight: 'var(--font-weight-semibold)' },
            /** Arrêter la machine : le seul aplat rouge de l'application. */
            'variant:arret': {
                backgroundColor: 'light-dark(#c9092e, #d7253a)',
                color: 'var(--color-on-dark)',
            },
        },
        // Une fenêtre passe devant les cartes : en sombre, elle est plus claire qu'elles.
        dialog: { base: { backgroundColor: 'var(--color-background-popover)' } },
        /** L'état de la machine se lit de loin. */
        'status-dot': {
            base: { width: '0.75rem', height: '0.75rem' },
            'variant:success': { backgroundColor: 'var(--color-success)' },
        },
        'side-nav-item': {
            selected: {
                backgroundColor: 'var(--color-accent)',
                color: 'var(--color-on-accent)',
                '--color-text-primary': 'var(--color-on-accent)',
                '--color-icon-primary': 'var(--color-on-accent)',
                '--color-icon-accent': 'var(--color-on-accent)',
            },
        },
    },
});
