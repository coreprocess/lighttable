// Runs against a server for development (`dev/server.sh`), through its own copy of the app or the dev server. Reports are
// isolated by the browser, so everything runs in three of them.

import process from 'node:process';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
    testDir: 'tests',
    timeout: 60_000,
    fullyParallel: true,
    forbidOnly: Boolean(process.env.CI),
    use: {
        baseURL: process.env.WEB_URL ?? 'http://127.0.0.1:8080',
        locale: 'en-GB',
        actionTimeout: 10_000,
        trace: 'retain-on-failure',
    },
    projects: [
        { name: 'chromium', use: devices['Desktop Chrome'] },
        {
            name: 'firefox',
            // without it, the test browser hands every PDF to the downloads
            use: { ...devices['Desktop Firefox'], launchOptions: { firefoxUserPrefs: { 'pdfjs.disabled': false } } },
        },
        { name: 'webkit', use: devices['Desktop Safari'] },
    ],
});
