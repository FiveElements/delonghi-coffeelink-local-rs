import inertia from '@inertiajs/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'storage/**', 'node_modules/**', 'resources/theme/genere/**'],
        options: { denyWarnings: true, reportUnusedDisableDirectives: 'error', typeAware: true, typeCheck: true },
        plugins: ['typescript', 'react', 'jsx-a11y', 'import', 'promise', 'unicorn', 'oxc'],
        categories: { correctness: 'error', suspicious: 'error', perf: 'error' },
        rules: {
            // Le JSX passe par le runtime automatique.
            'react/react-in-jsx-scope': 'off',
            // Une petite fonction reste près de son seul usage.
            'unicorn/consistent-function-scoping': 'off',
            // `version` et `demande` sont là exprès : leur changement fait relire.
            'react/exhaustive-effect-dependencies': 'off',
            // Astryx rend ses propres balises : l'annonce passe par `role="status"`.
            'jsx-a11y/prefer-tag-over-role': 'off',
            'import/no-unassigned-import': ['error', { allow: ['**/*.css'] }],
            // Un effet en bout de chaîne n'a rien à rendre.
            'promise/always-return': 'off',
            // `noImplicitReturns` le vérifie mieux : TypeScript sait qu'un `switch` est complet.
            'typescript/consistent-return': 'off',
            'typescript/no-deprecated': 'error',
            'eslint/eqeqeq': 'error',
            'react/rules-of-hooks': 'error',
            'react/exhaustive-deps': 'error',
            'typescript/consistent-type-imports': 'error',
            'typescript/no-explicit-any': 'error',
            'typescript/no-non-null-assertion': 'error',
            'typescript/no-misused-promises': 'error',
            'typescript/switch-exhaustiveness-check': 'error',
        },
        overrides: [
            {
                // Un jeu d'essai est partiel, et ce qu'il contient est connu.
                files: ['**/*.test.ts'],
                rules: { 'typescript/no-non-null-assertion': 'off', 'typescript/no-unsafe-type-assertion': 'off' },
            },
            {
                // Un scénario suit un ordre, dit où il en est, et connaît ce qu'il lit.
                files: ['essais/**'],
                rules: {
                    'eslint/no-await-in-loop': 'off',
                    'eslint/no-console': 'off',
                    'oxc/no-map-spread': 'off',
                    'typescript/no-unnecessary-type-parameters': 'off',
                    'typescript/no-unsafe-type-assertion': 'off',
                },
            },
        ],
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**', 'resources/theme/genere/**'],
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: 'resources/js/app.tsx',
            refresh: ['resources/views/**'],
            detectTls: false,
        }),
        inertia(),
        react(),
    ]),
    server: {
        host: 'localhost',
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
