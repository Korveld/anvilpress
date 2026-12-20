import { fileURLToPath } from 'node:url';

import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

// Vitest loads this config too; the build plugins have no part in unit tests, and Laravel's refuses to serve in CI.
const testing = Boolean(process.env.VITEST);

export default defineConfig(({ isSsrBuild }) => ({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', 'target/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**', 'themes/*/views/**', 'tests/fixtures/**'],
    },
    plugins: lazyPlugins(() =>
        testing
            ? [react()]
            : [
                  laravel({
                      input: ['resources/js/app.tsx', 'resources/css/admin.css', 'resources/js/admin.ts'],
                      refresh: ['resources/views/**', 'themes/**'],
                      detectTls: false,
                  }),
                  inertia(),
                  react(),
                  tailwindcss(),
              ],
    ),
    // Laravel's plugin adds this alias for the app; tests run without it.
    resolve: { alias: { '@': fileURLToPath(new URL('./resources/js', import.meta.url)) } },
    // Unit tests sit next to the code they test; the browser scenarios (`tests/browser`) run with Playwright.
    test: {
        include: ['resources/js/**/*.test.ts'],
        environment: 'jsdom',
    },
    ssr: isSsrBuild ? { noExternal: true } : undefined,
    server: {
        host: 'localhost',
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
}));
