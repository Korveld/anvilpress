// Starts AnvilPress for the browser scenarios: a database of their own, rebuilt and seeded on every start, and the
// server on a port of its own, so they never touch the development database. Run by Playwright (`webServer`).
import { spawn, spawnSync } from 'node:child_process';

const port = process.env.BROWSER_TESTS_PORT ?? '8001';
const env = {
    ...process.env,
    DATABASE_URL:
        process.env.BROWSER_TESTS_DATABASE_URL ?? 'postgres://anvilpress:anvilpress@127.0.0.1:5432/anvilpress_browser',
    SERVER_PORT: port,
    APP_URL: `http://127.0.0.1:${port}`,
    // The plugins the scenarios turn on (`tests/fixtures/installed-plugins`), as the Rust tests have them...
    PLUGINS_PATHS: 'plugins,tests/fixtures/installed-plugins',
};

// `--force` creates the database when it is missing and skips the production prompt.
const setup = spawnSync('cargo', ['run', '--quiet', '--', 'migrate:fresh', '--seed', '--force'], {
    env,
    stdio: 'inherit',
});
if (setup.status !== 0) process.exit(setup.status ?? 1);

const server = spawn('cargo', ['run', '--quiet'], { env, stdio: 'inherit' });
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => server.kill(signal));
server.on('exit', (code) => process.exit(code ?? 0));
