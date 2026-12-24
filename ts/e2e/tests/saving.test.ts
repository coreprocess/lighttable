// What a report saves by itself: nothing. Recording a trace looks into the page, which browsers take for a click, so
// these tests have none, and have a file of their own because Playwright sets that per file.

import { create, expect, report, signInAs, test } from './helpers.ts';

test.use({ trace: 'off' });

const html = `<!doctype html><title>Report</title><body><script>
    const link = document.body.appendChild(document.createElement('a'));
        link.href = 'data.csv';
        link.download = '';
        link.click();
        parent.postMessage({ type: 'lighttable:save', path: 'data.csv' }, '*');
        console.log('tried');
        </script>`;

test('a report saves nothing without a click', async ({ page }) => {
    await signInAs(page, 'anna');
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

test('a click that led to a report is not taken for one in it', async ({ page }) => {
    await signInAs(page, 'anna');
    const { title } = await create(page, 'anna', { 'index.html': html, 'data.csv': 'a;b' });
    const saved: string[] = [];
    page.on('download', (download) => saved.push(download.suggestedFilename()));
    await page.goto('/');
    await page.getByRole('link', { name: title }).click();
    const question = page.getByRole('alertdialog', { name: 'Save a file?' });
    await expect(question).toContainText('data.csv');
    expect(saved).toEqual([]);
    const download = page.waitForEvent('download');
    await question.getByRole('button', { name: 'Save the file' }).click();
    expect((await download).suggestedFilename()).toBe('data.csv');
});

test('a click in a report saves its file', async ({ page }) => {
    await signInAs(page, 'anna');
    const page_ = '<!doctype html><a href="data.csv" download>Data</a><script>console.log("there")</script>';
    const { id, title } = await create(page, 'anna', { 'index.html': page_, 'data.csv': 'a;b' });
    // looking for the link before the report is there would count as a click, too
    const there = page.waitForEvent('console', (message) => message.text() === 'there');
    await page.goto(`/a/${id}`);
    await there;
    const download = page.waitForEvent('download');
    await report(page, title).getByRole('link', { name: 'Data' }).click();
    expect((await download).suggestedFilename()).toBe('data.csv');
});
