// Starts AnvilPress for the browser scenarios: a database of their own, rebuilt and seeded on every start, and the
// server on a port of its own, so they never touch the development database. Run by Playwright (`webServer`).
import { spawn, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, rmSync } from 'node:fs';

const port = process.env.BROWSER_TESTS_PORT ?? '8001';
const env = {
    ...process.env,
    DATABASE_URL:
        process.env.BROWSER_TESTS_DATABASE_URL ?? 'postgres://anvilpress:anvilpress@127.0.0.1:5432/anvilpress_browser',
    SERVER_PORT: port,
    APP_URL: `http://127.0.0.1:${port}`,
    // The plugins the scenarios turn on: the Rust tests' (`tests/fixtures/installed-plugins`) and the examples...
    PLUGINS_PATHS: 'tests/fixtures/installed-plugins,target/browser-plugins',
};

// The example plugins, built and installed as `examples/plugins/README.md` says...
const examples = 'examples/plugins';
const built = spawnSync(
    'cargo',
    [
        'build',
        '--release',
        '--quiet',
        '--target',
        'wasm32-unknown-unknown',
        '--target-dir',
        `${examples}/target`,
    ].concat('--manifest-path', `${examples}/Cargo.toml`),
    { stdio: 'inherit' },
);
if (built.status !== 0) process.exit(built.status ?? 1);
rmSync('target/browser-plugins', { recursive: true, force: true });
for (const plugin of ['reading-time', 'table-of-contents', 'content-stats']) {
    const installed = `target/browser-plugins/${plugin}`;
    mkdirSync(installed, { recursive: true });
    const module = `${plugin.replaceAll('-', '_')}.wasm`;
    cpSync(`${examples}/target/wasm32-unknown-unknown/release/${module}`, `${installed}/plugin.wasm`);
    for (const part of ['plugin.toml', 'assets', 'admin']) {
        const source = `${examples}/${plugin}/${part}`;
        if (existsSync(source)) cpSync(source, `${installed}/${part}`, { recursive: true });
    }
}

// `--force` creates the database when it is missing and skips the production prompt.
const setup = spawnSync('cargo', ['run', '--quiet', '--', 'migrate:fresh', '--seed', '--force'], {
    env,
    stdio: 'inherit',
});
if (setup.status !== 0) process.exit(setup.status ?? 1);

const server = spawn('cargo', ['run', '--quiet'], { env, stdio: 'inherit' });
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => server.kill(signal));
server.on('exit', (code) => process.exit(code ?? 0));
