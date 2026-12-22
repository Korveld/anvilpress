import Alpine from '@alpinejs/csp';
import htmx from 'htmx.org';

import { releaseReloadStreamsOnPageHide } from './dev-reload';
import { menuEditor } from './menus/editor';
import { pluginFrame } from './plugins/frame';

// The admin's Content Security Policy allows no eval and no inline styles without the nonce: nothing here relies on
// hx-on or js: expressions, and the admin has no htmx indicators to style...
htmx.config.allowEval = false;
htmx.config.includeIndicatorStyles = false;

if (import.meta.env.DEV) releaseReloadStreamsOnPageHide();

type Theme = 'system' | 'light' | 'dark';

const themes: Theme[] = ['system', 'light', 'dark'];

function storedTheme(): Theme {
    const theme = localStorage.getItem('theme');

    return themes.includes(theme as Theme) ? (theme as Theme) : 'system';
}

function applyTheme(theme: Theme): void {
    if (theme === 'system') {
        localStorage.removeItem('theme');
        delete document.documentElement.dataset.theme;
    } else {
        localStorage.setItem('theme', theme);
        document.documentElement.dataset.theme = theme;
    }
}

Alpine.data('themeSwitcher', () => ({
    theme: storedTheme(),

    choose(theme: Theme) {
        this.theme = theme;
        applyTheme(theme);
    },

    isActive(theme: Theme) {
        return this.theme === theme;
    },
}));

Alpine.data('confirmDialog', () => ({
    open() {
        (this.$refs.dialog as HTMLDialogElement).showModal();
    },

    close() {
        (this.$refs.dialog as HTMLDialogElement).close();
    },
}));

/** The front page choice in the reading settings: the page picker shows only for a static page. */
Alpine.data('frontPage', () => ({
    shows: '',

    init() {
        this.shows = (this.$root as HTMLElement).dataset.shows ?? 'posts';
    },

    get showsPage() {
        return this.shows === 'page';
    },
}));

/** A preset choice with a field for a format of one's own: typing in the field picks it. */
Alpine.data('customFormat', () => ({
    chooseCustom() {
        (this.$refs.custom as HTMLInputElement).checked = true;
    },
}));

/** The media library's upload form: sends as soon as files are chosen or dropped anywhere on the library... */
Alpine.data('uploader', () => ({
    dragging: false,
    uploading: false,

    dragOver() {
        this.dragging = true;
    },

    dragLeave() {
        this.dragging = false;
    },

    upload() {
        this.uploading = true;
        (this.$refs.form as HTMLFormElement).requestSubmit();
    },

    drop(event: DragEvent) {
        this.dragging = false;

        const files = event.dataTransfer?.files;
        if (!files?.length || this.uploading) return;

        (this.$refs.input as HTMLInputElement).files = files;
        this.upload();
    },
}));

Alpine.data('menuEditor', menuEditor);
Alpine.data('pluginFrame', pluginFrame);

document.addEventListener('htmx:configRequest', (event) => {
    const token = document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content;

    if (token) {
        (event as CustomEvent<{ headers: Record<string, string> }>).detail.headers['X-CSRF-TOKEN'] = token;
    }
});

window.Alpine = Alpine;
window.htmx = htmx;

Alpine.start();

declare global {
    interface Window {
        Alpine: typeof Alpine;
        htmx: typeof htmx;
    }
}
