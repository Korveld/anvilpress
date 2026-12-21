import { createInertiaApp, router } from '@inertiajs/react';

import { releaseReloadStreamsOnPageHide } from './dev-reload';

if (import.meta.env.DEV && typeof window !== 'undefined') releaseReloadStreamsOnPageHide();

void createInertiaApp({
    serverHead: true,
    // The progress bar adds a <style>, which the admin's Content Security Policy runs only with the request's nonce...
    nonce:
        typeof document === 'undefined'
            ? undefined
            : document.querySelector<HTMLMetaElement>('meta[property="csp-nonce"]')?.nonce || undefined,
    progress: {
        color: '#E43717',
    },
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
