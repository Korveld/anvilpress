/**
 * The admin's side of the bridge to a plugin's own page, which runs in `<iframe sandbox>` without an origin of its own
 * (`docs/plugins.md`, "Pages with your own scripts"; the plugin's side is `packages/plugin-ui`). Whatever the frame
 * sends is untrusted: only these messages are answered, only from that frame, and every part of them is checked.
 */

export const VERSION = 1;

const TONES = ['info', 'success', 'warning', 'danger'] as const;
export type Tone = (typeof TONES)[number];

export interface Theme {
    scheme: 'light' | 'dark';
    tokens: Record<string, string>;
}

/** What an action came to, as `plugin_page_actions::store` answers. */
export type CallResult =
    | { ok: true; data: unknown; message: string | null; to: string | null }
    | { ok: false; message: string; errors: Record<string, string> };

/** What the bridge needs from the page around the frame. */
export interface Host {
    plugin: string;
    page: string;
    query: Record<string, string>;
    origin: string;
    theme: () => Theme;
    act: (action: string, data: Record<string, unknown>) => Promise<CallResult>;
    navigate: (address: string) => void;
    notify: (message: string, tone: Tone) => void;
    resize: (height: number) => void;
}

const MAX_CALLS = 10;
const MAX_MESSAGE = 300;
const MAX_HEIGHT = 20_000;

export class Bridge {
    private running = 0;

    constructor(
        private readonly frame: () => Window | null,
        private readonly host: Host,
    ) {}

    /** Tells the frame where it is; it may be sent more than once, since either side may be ready first. */
    greet(): void {
        this.send({ type: 'init', page: this.host.page, query: this.host.query, theme: this.host.theme() });
    }

    themeChanged(): void {
        this.send({ type: 'theme', theme: this.host.theme() });
    }

    async receive(event: Pick<MessageEvent, 'source' | 'data'>): Promise<void> {
        const frame = this.frame();
        const message: unknown = event.data;
        if (!frame || event.source !== frame || !isRecord(message) || message.anvilpress !== VERSION) return;

        switch (message.type) {
            case 'ready':
                this.greet();
                break;
            case 'call':
                await this.call(message);
                break;
            case 'navigate': {
                const address = adminAddress(message.link, this.host.plugin, this.host.origin);
                if (address) this.host.navigate(address);
                break;
            }
            case 'notify':
                if (typeof message.message === 'string' && message.message.trim()) {
                    this.host.notify(message.message.slice(0, MAX_MESSAGE), tone(message.tone));
                }
                break;
            case 'resize':
                if (typeof message.height === 'number' && message.height > 0) {
                    this.host.resize(Math.min(Math.ceil(message.height), MAX_HEIGHT));
                }
                break;
        }
    }

    private async call({ id, action, data }: Record<string, unknown>): Promise<void> {
        if (typeof id !== 'number') return;
        if (typeof action !== 'string' || !/^[a-z][a-z0-9_]{0,63}$/.test(action) || !isRecord(data)) {
            this.refuse(id, "That isn't an action.");
            return;
        }
        if (this.running >= MAX_CALLS) {
            this.refuse(id, 'Too many calls at once.');
            return;
        }

        this.running++;
        const result = await this.host.act(action, data).finally(() => this.running--);
        if (!result.ok) {
            this.refuse(id, result.message, result.errors);
            return;
        }
        this.send({ type: 'result', id, ok: true, data: result.data });
        // The server checked where it goes, and the page there shows the message...
        if (result.to) this.host.navigate(result.to);
        else if (result.message) this.host.notify(result.message, 'success');
    }

    private refuse(id: number, message: string, errors: Record<string, string> = {}): void {
        this.send({ type: 'result', id, ok: false, message, errors });
    }

    /** A sandboxed frame has no origin to name; the admin's policy lets it show only the site's own files. */
    private send(message: Record<string, unknown>): void {
        this.frame()?.postMessage({ anvilpress: VERSION, ...message }, '*');
    }
}

/** The address of a link from the frame, or null for one that leaves the admin; the server checks the plugin's others. */
export function adminAddress(link: unknown, plugin: string, origin: string): string | null {
    if (!isRecord(link)) return null;

    if (typeof link.page === 'string') {
        if (!/^[a-z][a-z0-9-]{0,63}$/.test(link.page)) return null;
        const url = new URL(`/admin/p/${plugin}/${link.page}`, origin);
        for (const [key, value] of Object.entries(isRecord(link.query) ? link.query : {})) {
            if (typeof value === 'string' || typeof value === 'number') url.searchParams.set(key, String(value));
        }
        return url.href;
    }

    if (typeof link.admin !== 'string' || !link.admin.startsWith('/') || !URL.canParse(link.admin, origin)) return null;
    // Parsed first: `..`, `%2e` and backslashes mean here what they'd mean to the browser...
    const url = new URL(link.admin, origin);
    const inside = url.origin === origin && (url.pathname === '/admin' || url.pathname.startsWith('/admin/'));

    return inside ? url.href : null;
}

function tone(value: unknown): Tone {
    return TONES.find((known) => known === value) ?? 'info';
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null && !Array.isArray(value);
}
