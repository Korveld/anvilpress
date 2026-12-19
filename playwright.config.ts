import { defineConfig, devices } from '@playwright/test';

const port = process.env.BROWSER_TESTS_PORT ?? '8001';
const baseURL = `http://127.0.0.1:${port}`;
const ci = Boolean(process.env.CI);

/**
 * The editor's scenarios in a real browser, against AnvilPress on a port and database of their own
 * (`scripts/browser-tests-server.mjs`). Locally they use the installed Chrome; CI installs Chromium.
 */
export default defineConfig({
    testDir: 'tests/browser',
    // One server and database: scenarios run one at a time.
    workers: 1,
    retries: ci ? 1 : 0,
    reporter: ci ? [['github'], ['list']] : 'list',
    use: {
        baseURL,
        trace: 'retain-on-failure',
    },
    projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], channel: ci ? undefined : 'chrome' } }],
    webServer: {
        command: 'node scripts/browser-tests-server.mjs',
        url: `${baseURL}/up`,
        reuseExistingServer: !ci,
        // The first run compiles the server.
        timeout: 600_000,
        stdout: ci ? 'pipe' : 'ignore',
    },
});
