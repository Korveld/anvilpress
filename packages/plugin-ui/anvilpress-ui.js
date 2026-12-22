// SPDX-License-Identifier: MIT OR Apache-2.0
//
// The bridge between a plugin's own page in the AnvilPress admin and the admin around it. The page runs in a sandboxed
// frame, so messages are all it has: every one carries `anvilpress: 1`, the version of the bridge.

const VERSION = 1;

export class CallError extends Error {
    constructor(message, errors = {}) {
        super(message);
        this.name = 'CallError';
        this.errors = errors;
    }
}

export function connect({ autoResize = true, applyTheme = true } = {}) {
    const { parent } = window;
    if (parent === window) {
        return Promise.reject(new Error("This page works only inside the site's admin."));
    }

    const calls = new Map();
    const listeners = new Set();
    let nextId = 1;
    let admin = null;
    let theme = null;

    // The page can't know the admin's address, and nothing it sends is for anyone else's eyes: the admin lets the frame
    // show only the site's own files...
    const send = (message) => parent.postMessage({ anvilpress: VERSION, ...message }, '*');

    function useTheme(next) {
        theme = next;
        if (applyTheme) {
            const { style } = document.documentElement;
            style.colorScheme = theme.scheme;
            for (const [name, value] of Object.entries(theme.tokens)) style.setProperty(name, value);
        }
        for (const listener of listeners) listener(theme);
    }

    function followHeight() {
        const report = () => {
            const height = Math.ceil(document.documentElement.getBoundingClientRect().height);
            if (height > 0) send({ type: 'resize', height });
        };
        new ResizeObserver(report).observe(document.documentElement);
        report();
    }

    return new Promise((resolve) => {
        window.addEventListener('message', ({ source, data }) => {
            if (source !== parent || data?.anvilpress !== VERSION) return;

            if (data.type === 'init' && !admin) {
                useTheme(data.theme);
                admin = {
                    page: data.page,
                    query: data.query,
                    get theme() {
                        return theme;
                    },
                    call: (action, input = {}) =>
                        new Promise((done, failed) => {
                            const id = nextId++;
                            calls.set(id, { done, failed });
                            send({ type: 'call', id, action, data: input });
                        }),
                    navigate: (link) => send({ type: 'navigate', link }),
                    notify: (message, tone = 'info') => send({ type: 'notify', message, tone }),
                    resize: (height) => send({ type: 'resize', height }),
                    onTheme(listener) {
                        listeners.add(listener);
                        return () => listeners.delete(listener);
                    },
                };
                if (autoResize) followHeight();
                resolve(admin);
            } else if (data.type === 'theme' && admin) {
                useTheme(data.theme);
            } else if (data.type === 'result') {
                const call = calls.get(data.id);
                calls.delete(data.id);
                if (data.ok) call?.done(data.data);
                else call?.failed(new CallError(data.message, data.errors));
            }
        });
        // The admin greets the frame when its own script starts; if that was before this page was there, this asks
        // for the greeting again...
        send({ type: 'ready' });
    });
}
