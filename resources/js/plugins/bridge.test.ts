import { describe, expect, it, vi } from 'vitest';

import { adminAddress, Bridge, type CallResult, type Host } from './bridge';

const ORIGIN = 'https://example.com';

function setUp(act: Host['act'] = async () => ({ ok: true, data: [1], message: null, to: null })) {
    const posted: Record<string, unknown>[] = [];
    const frame = { postMessage: (message: Record<string, unknown>) => posted.push(message) } as unknown as Window;
    const host = {
        plugin: 'stats',
        page: 'chart',
        query: { year: '2026' },
        origin: ORIGIN,
        theme: () => ({ scheme: 'dark' as const, tokens: { '--ap-bg-surface': 'rgb(24, 24, 27)' } }),
        act: vi.fn(act),
        navigate: vi.fn(),
        notify: vi.fn(),
        resize: vi.fn(),
    } satisfies Host;
    const bridge = new Bridge(() => frame, host);
    const send = (message: unknown, source: unknown = frame) =>
        bridge.receive({ source: source as Window, data: message });

    return { posted, host, bridge, send };
}

describe('the bridge', () => {
    it('greets the frame with its page, query and theme', async () => {
        const { posted, send } = setUp();
        await send({ anvilpress: 1, type: 'ready' });

        expect(posted).toEqual([
            {
                anvilpress: 1,
                type: 'init',
                page: 'chart',
                query: { year: '2026' },
                theme: { scheme: 'dark', tokens: { '--ap-bg-surface': 'rgb(24, 24, 27)' } },
            },
        ]);
    });

    it('ignores other windows and messages that are not its own', async () => {
        const { posted, host, send } = setUp();
        const call = { anvilpress: 1, type: 'call', id: 1, action: 'months', data: {} };
        await send(call, window);
        await send(call, null);
        await send({ ...call, anvilpress: 2 });
        await send({ anvilpress: 1, type: 'eval', code: 'alert(1)' });
        for (const message of [null, 'call', 7, [call]]) await send(message);

        expect(host.act).not.toHaveBeenCalled();
        expect(posted).toEqual([]);
    });

    it('carries out calls and answers each by its id', async () => {
        const { posted, host, send } = setUp();
        await send({ anvilpress: 1, type: 'call', id: 4, action: 'months', data: { year: 2026 } });

        expect(host.act).toHaveBeenCalledWith('months', { year: 2026 });
        expect(posted).toEqual([{ anvilpress: 1, type: 'result', id: 4, ok: true, data: [1] }]);
    });

    it('refuses actions that would change the address', async () => {
        const { posted, host, send } = setUp();
        for (const action of ['../../posts', 'a/b', '', 'A', 7]) {
            await send({ anvilpress: 1, type: 'call', id: 1, action, data: {} });
        }

        expect(host.act).not.toHaveBeenCalled();
        expect(posted.every((message) => message.ok === false)).toBe(true);
        expect(posted).toHaveLength(5);
    });

    it('hands over errors by field', async () => {
        const errors = { year: 'Year is required.' };
        const { posted, host, send } = setUp(async () => ({ ok: false, message: 'Year is required.', errors }));
        await send({ anvilpress: 1, type: 'call', id: 1, action: 'months', data: {} });

        expect(posted[0]).toMatchObject({ ok: false, message: 'Year is required.', errors });
        expect(host.notify).not.toHaveBeenCalled();
    });

    it('shows what an action says, or goes where it leads', async () => {
        const done = { ok: true, data: null, message: 'Saved.' } as const;
        const staying = setUp(async () => ({ ...done, to: null }));
        await staying.send({ anvilpress: 1, type: 'call', id: 1, action: 'save', data: {} });
        expect(staying.host.notify).toHaveBeenCalledWith('Saved.', 'success');
        expect(staying.host.navigate).not.toHaveBeenCalled();

        const leaving = setUp(async () => ({ ...done, to: `${ORIGIN}/admin/posts` }));
        await leaving.send({ anvilpress: 1, type: 'call', id: 1, action: 'save', data: {} });
        expect(leaving.host.navigate).toHaveBeenCalledWith(`${ORIGIN}/admin/posts`);
        expect(leaving.host.notify).not.toHaveBeenCalled();
    });

    it('runs only so many calls at once', async () => {
        let finish: (result: CallResult) => void = () => {};
        const running = new Promise<CallResult>((resolve) => (finish = resolve));
        const { posted, host, send } = setUp(() => running);
        const calls = Array.from({ length: 12 }, (_, id) =>
            send({ anvilpress: 1, type: 'call', id, action: 'months', data: {} }),
        );

        expect(host.act).toHaveBeenCalledTimes(10);
        expect(posted.map((message) => message.id)).toEqual([10, 11]);
        finish({ ok: true, data: null, message: null, to: null });
        await Promise.all(calls);
        await send({ anvilpress: 1, type: 'call', id: 12, action: 'months', data: {} });
        expect(host.act).toHaveBeenCalledTimes(11);
    });

    it('keeps notes short and heights sensible', async () => {
        const { host, send } = setUp();
        await send({ anvilpress: 1, type: 'notify', message: 'x'.repeat(1000), tone: 'loud' });
        await send({ anvilpress: 1, type: 'notify', message: { html: '<b>' } });
        expect(host.notify.mock.calls).toEqual([['x'.repeat(300), 'info']]);

        for (const height of [120.4, 1e9, -5, Number.NaN, '40px']) {
            await send({ anvilpress: 1, type: 'resize', height });
        }
        expect(host.resize.mock.calls).toEqual([[121], [20_000]]);
    });
});

describe('links from the frame', () => {
    const address = (link: unknown) => adminAddress(link, 'stats', ORIGIN);

    it("lead to the plugin's pages and the admin's", () => {
        expect(address({ page: 'chart', query: { year: 2026, q: 'a & b' } })).toBe(
            `${ORIGIN}/admin/p/stats/chart?year=2026&q=a+%26+b`,
        );
        expect(address({ admin: '/admin' })).toBe(`${ORIGIN}/admin`);
        expect(address({ admin: '/admin/posts?status=draft' })).toBe(`${ORIGIN}/admin/posts?status=draft`);
    });

    it.each([
        '/',
        '/blog',
        '/administrator',
        'admin/posts',
        '/admin/../blog',
        '/admin/%2e%2e/blog',
        '/admin\\..\\blog',
        '//evil.example/admin/',
        '/\\evil.example/admin/',
        'https://evil.example/admin/',
        'javascript:alert(1)',
        ' /admin',
        7,
    ])('never leave the admin: %s', (admin) => {
        expect(address({ admin })).toBeNull();
    });

    it('name pages by their slugs', () => {
        for (const page of ['../posts', 'a/b', '', 'A']) expect(address({ page })).toBeNull();
        expect(address('/admin')).toBeNull();
    });
});
