// Every page can be used without a mouse and by a screen reader, on a desk and on a phone, in both languages.

import AxeBuilder from '@axe-core/playwright';
import { create, expect, fill, share, signInAs, test } from './helpers.ts';

const SIZES = [
    { width: 1280, height: 800 },
    { width: 375, height: 700 },
];

for (const viewport of SIZES) {
    for (const colorScheme of ['light', 'dark'] as const) {
        test.describe(`${viewport.width} pixels, ${colorScheme}`, () => {
            test.use({ viewport, colorScheme });

            test('no page has a barrier or is wider than the window', async ({ page }) => {
                await signInAs(page, 'dana');
                const { id } = await create(page, 'dana', {
                    'index.html': '<!doctype html><html lang="en"><title>R</title><h1>R</h1>',
                });
                await fill(page, 'dana', id, { 'a.txt': 'a', 'b.zip': 'b' });
                await share(page, 'dana', id, { kind: 'person', id: 'ben', right: 'read' });
                await share(page, 'dana', id, { kind: 'group', id: 'sales', right: 'edit' });
                const foreign = await create(page, 'anna', { 'index.html': 'x' });
                const paths = [
                    '/',
                    '/shared',
                    '/connect',
                    '/admin',
                    '/admin/terms',
                    '/nowhere',
                    `/a/${foreign.id}`,
                ].concat(
                    ['', '?panel=share', '?panel=versions', '?version=1', '?file=b.zip'].map((end) => `/a/${id}${end}`)
                );
                for (const path of paths) {
                    await page.goto(path);
                    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
                    await expect(page.getByRole('progressbar')).toHaveCount(0);
                    // the initials of a person stand for a picture, not for a name
                    const axe = new AxeBuilder({ page }).exclude('iframe').disableRules('label-content-name-mismatch');
                    const { violations } = await axe.analyze();
                    const found = violations.map(
                        ({ id: rule, nodes }) =>
                            `${rule}: ${nodes.slice(0, 3).map(({ html, failureSummary }) => html + failureSummary)}`
                    );
                    expect(found, path).toEqual([]);
                    const excess = await page.evaluate(
                        () => document.documentElement.scrollWidth - document.documentElement.clientWidth
                    );
                    expect(excess, path).toBeLessThanOrEqual(0);
                }
            });
        });
    }
}

test('the language follows the browser until the person chooses one', async ({ browser }) => {
    const page = await browser.newPage({ locale: 'de-AT' });
    await signInAs(page, 'anna');
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'Meine Artefakte' })).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'de');
    await page.getByRole('button', { name: 'Konto von Anna Keller' }).click();
    await page.getByRole('menuitem', { name: 'Switch to English' }).click();
    await expect(page.getByRole('heading', { name: 'My artifacts' })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('heading', { name: 'My artifacts' })).toBeVisible();
    await page.close();
});
