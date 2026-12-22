import type { AlpineComponent } from 'alpinejs';

import { Bridge, type CallResult, type Theme, type Tone } from './bridge';

interface Toast {
    id: number;
    message: string;
    tone: Tone;
}

/** The palette a plugin's page gets, so it looks like the admin around it; `docs/plugins.md` lists it. */
const TOKENS = [
    '--ap-bg-canvas',
    '--ap-bg-surface',
    '--ap-bg-elevated',
    '--ap-border-subtle',
    '--ap-border-strong',
    '--ap-text-primary',
    '--ap-text-secondary',
    '--ap-text-muted',
    '--ap-accent-brand',
    '--ap-accent-primary',
    '--ap-accent-hover',
    '--ap-accent-subtle',
    '--ap-accent-text',
    '--ap-status-success',
    '--ap-status-warning',
    '--ap-status-danger',
];

const TOAST_CLASSES: Record<Tone, string> = {
    info: 'border-line-strong',
    success: 'border-success/50',
    warning: 'border-warning/50',
    danger: 'border-danger/50',
};

const TOAST_MILLISECONDS = 6000;
const MAX_TOASTS = 3;

/** A plugin's page in its frame: carries the bridge's messages and shows the notes the plugin sends. */
export function pluginFrame() {
    let nextToast = 1;
    const cleanups: (() => void)[] = [];

    return component({
        toasts: [] as Toast[],

        init() {
            const frame = this.$refs.frame as HTMLIFrameElement;
            const { plugin = '', page = '' } = this.$root.dataset;
            const bridge = new Bridge(() => frame.contentWindow, {
                plugin,
                page,
                query: Object.fromEntries(new URLSearchParams(location.search)),
                origin: location.origin,
                theme: () => currentTheme(this.$root),
                act: (action, data) => act(`/admin/p/${plugin}/${page}/${action}`, action, data),
                navigate: (address) => location.assign(address),
                notify: (message, tone) => this.show(message, tone),
                resize: (height) => {
                    frame.style.height = `${height}px`;
                },
            });

            const receive = (event: MessageEvent) => void bridge.receive(event);
            window.addEventListener('message', receive);
            cleanups.push(() => window.removeEventListener('message', receive));

            const themeChanged = () => bridge.themeChanged();
            const observer = new MutationObserver(themeChanged);
            observer.observe(document.documentElement, { attributeFilter: ['data-theme'] });
            cleanups.push(() => observer.disconnect());
            const system = matchMedia('(prefers-color-scheme: dark)');
            system.addEventListener('change', themeChanged);
            cleanups.push(() => system.removeEventListener('change', themeChanged));

            bridge.greet();
        },

        destroy() {
            cleanups.forEach((cleanup) => cleanup());
        },

        show(message: string, tone: Tone) {
            const id = nextToast++;
            this.toasts = [...this.toasts, { id, message, tone }].slice(-MAX_TOASTS);
            setTimeout(() => this.dismiss(id), TOAST_MILLISECONDS);
        },

        dismiss(id: number) {
            this.toasts = this.toasts.filter((toast) => toast.id !== id);
        },

        toastClasses(toast: Toast): string {
            return TOAST_CLASSES[toast.tone];
        },
    });
}

/** Gives the object Alpine's `this`, with `$refs`, `$root` and the component's own fields. */
function component<T>(data: AlpineComponent<T>): AlpineComponent<T> {
    return data;
}

/** The tokens are `light-dark()` pairs; a probe has the browser work out the colour each means now. */
function currentTheme(root: HTMLElement): Theme {
    const probe = document.createElement('span');
    probe.hidden = true;
    root.append(probe);
    const style = getComputedStyle(probe);
    const tokens = Object.fromEntries(
        TOKENS.map((name) => {
            probe.style.color = `var(${name})`;
            return [name, style.color];
        }),
    );
    probe.remove();

    const chosen = document.documentElement.dataset.theme;
    const dark = chosen ? chosen === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;

    return { scheme: dark ? 'dark' : 'light', tokens };
}

/** Sends an action as the signed-in person: the token and the session are the admin's, and never reach the frame. */
async function act(address: string, action: string, data: Record<string, unknown>): Promise<CallResult> {
    const token = document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content ?? '';

    try {
        const response = await fetch(address, {
            method: 'POST',
            headers: { Accept: 'application/json', 'Content-Type': 'application/json', 'X-CSRF-TOKEN': token },
            body: JSON.stringify({ [action]: data }),
        });
        const answer = (await response.json()) as {
            message?: string | null;
            to?: string | null;
            data?: unknown;
            errors?: Record<string, string>;
        };
        if (response.ok) {
            return { ok: true, data: answer.data ?? null, message: answer.message ?? null, to: answer.to ?? null };
        }

        return { ok: false, message: answer.message || 'The admin refused that.', errors: answer.errors ?? {} };
    } catch {
        return { ok: false, message: "The site didn't answer. Try again.", errors: {} };
    }
}
