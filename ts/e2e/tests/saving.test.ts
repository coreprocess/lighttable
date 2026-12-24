// What a report saves by itself: nothing. Recording a trace looks into the page, which browsers take for a click, so
// this test has none, and has a file of its own because Playwright sets that per file.

import { create, expect, signInAs, test } from './helpers.ts';

test.use({ trace: 'off' });

test('a report saves nothing without a click', async ({ page }) => {
    await signInAs(page, 'anna');
    const html = `<!doctype html><title>Report</title><body><script>
        const link = document.body.appendChild(document.createElement('a'));
        link.href = 'data.csv';
        link.download = '';
        link.click();
        parent.postMessage({ type: 'lighttable:save', path: 'data.csv' }, '*');
        console.log('tried');
        </script>`;
    const { id } = await create(page, 'anna', { 'index.html': html, 'data.csv': 'a;b' });
    const saved: string[] = [];
    page.on('download', (download) => saved.push(download.suggestedFilename()));
    // nor does the test look into it
    const tried = page.waitForEvent('console', (message) => message.text() === 'tried');
    await page.goto(`/a/${id}`);
    await tried;
    await page.waitForTimeout(500);
    expect(saved).toEqual([]);
});
