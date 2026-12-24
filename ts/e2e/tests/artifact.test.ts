// What people do with artifacts, from the upload to the end.

import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { button, create, expect, fill, report, send, share, signInAs, test, uniqueTitle } from './helpers.ts';

test('a folder is uploaded, shown and shared', async ({ page, browser }, { outputDir }) => {
    const folder = join(outputDir, 'november');
    await mkdir(join(folder, 'img'), { recursive: true });
    await writeFile(join(folder, 'index.html'), '<!doctype html><h1>November</h1><img src="img/a b.svg" alt="Bars">');
    await writeFile(join(folder, 'img', 'a b.svg'), '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="9"/>');
    await writeFile(join(folder, '.DS_Store'), 'leftover');

    await signInAs(page, 'anna');
    await page.goto('/');
    await button(page, 'Upload').click();
    const dialog = page.getByRole('alertdialog');
    await dialog.getByRole('button', { name: 'Upload', exact: true }).click();
    await expect(dialog.getByText('Choose files or a folder first.')).toBeVisible();
    await dialog.getByLabel('Choose a folder').and(page.locator('input')).setInputFiles(folder);
    await expect(dialog.getByText('Folder “november”')).toBeVisible();
    await expect(dialog.getByText('2 files')).toBeVisible();
    await expect(dialog.getByLabel('Title')).toHaveValue('november');
    const title = uniqueTitle();
    await dialog.getByLabel('Title').fill(title);
    await dialog.getByRole('button', { name: 'Upload', exact: true }).click();

    await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
    await expect(report(page, title).getByRole('heading', { name: 'November' })).toBeVisible();
    const image = report(page, title).getByRole('img', { name: 'Bars' });
    await expect.poll(() => image.evaluate((it: HTMLImageElement) => it.naturalWidth)).toBe(40);

    await button(page, 'Share').click();
    const panel = page.getByRole('complementary', { name: 'Share' });
    await expect(panel.getByText('You, the only person who can edit')).toBeVisible();
    await panel.getByRole('combobox', { name: 'Add a person or team' }).fill('ben');
    await page.getByRole('option', { name: 'Ben Vogt' }).click();
    await expect(panel.getByRole('combobox', { name: 'Right of Ben Vogt' })).toHaveValue('read');

    const other = await browser.newPage({ locale: 'de-DE' });
    await signInAs(other, 'ben');
    await other.goto('/shared');
    await other.getByRole('link', { name: title }).click();
    await expect(other.getByText('du darfst nur lesen, bearbeiten kann es Anna Keller')).toBeVisible();
    await expect(button(other, 'Teilen')).toBeHidden();
    await expect(other.frameLocator('iframe').getByRole('heading', { name: 'November' })).toBeVisible();

    await panel.getByRole('button', { name: 'Remove Ben Vogt' }).click();
    await expect(panel.getByText('Ben Vogt')).toBeHidden();
    await other.reload();
    await expect(other.getByRole('heading', { name: 'Du hast hier keinen Zugriff' })).toBeVisible();
    await expect(other.getByText('anna.keller@example.com')).toBeVisible();
    await other.close();
});

test('everyone can read what is shared with the organisation', async ({ page }) => {
    await signInAs(page, 'anna');
    const { id, title } = await create(page, 'anna', { 'index.html': '<h1>All</h1>' });
    await page.goto(`/a/${id}?panel=share`);
    const everyone = page.getByRole('switch', { name: 'Everyone in the organisation' });
    await everyone.click();
    await expect(everyone).toBeChecked();
    const { data } = await send(page, 'carla', 'GET', `/artifacts?view=shared&q=${encodeURIComponent(title)}`);
    expect(data).toMatchObject([{ id, right: 'read' }]);
    await everyone.click();
    await expect(everyone).not.toBeChecked();
});

test('whoever gives up the right to edit is asked first', async ({ page }) => {
    await signInAs(page, 'anna');
    const { id, title } = await create(page, 'anna', { 'index.html': '<h1>Ours</h1>' });
    await share(page, 'anna', id, { kind: 'person', id: 'ben', right: 'edit' });
    await page.goto(`/a/${id}?panel=share`);
    await page.getByRole('combobox', { name: 'Right of Anna Keller' }).selectOption('read');
    await page.getByRole('alertdialog').getByRole('button', { name: 'Only read' }).click();
    await expect(page.getByText('you can only read, Ben Vogt can edit')).toBeVisible();
    await expect(button(page, 'Share')).toBeHidden();
    await expect(report(page, title).getByRole('heading', { name: 'Ours' })).toBeVisible();
});

test('an old version is looked at, brought back and deleted', async ({ page }) => {
    await signInAs(page, 'anna');
    const { id, title } = await create(page, 'anna', { 'index.html': '<h1>First</h1>' });
    await fill(page, 'anna', id, { 'index.html': '<h1>Second</h1>' });
    await page.goto(`/a/${id}`);
    const heading = (name: string) => report(page, title).getByRole('heading', { name });
    await expect(heading('Second')).toBeVisible();

    await button(page, 'Versions').click();
    const panel = page.getByRole('complementary', { name: 'Versions' });
    await panel.getByRole('button', { name: 'View' }).click();
    await expect(heading('First')).toBeVisible();
    await expect(page.getByText('You are looking at version 1')).toBeVisible();
    await button(page, 'To the current version').click();
    await expect(heading('Second')).toBeVisible();

    await panel.getByRole('button', { name: 'Restore' }).click();
    await expect(heading('First')).toBeVisible();
    await expect(panel.getByText('Version 3')).toBeVisible();

    await panel.getByRole('listitem').filter({ hasText: 'Version 1' }).getByRole('button', { name: 'Delete' }).click();
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete for good' }).click();
    await expect(panel.getByText('Version 1')).toBeHidden();
});

test('a new version replaces the one the person saw, and no other', async ({ page }) => {
    await signInAs(page, 'anna');
    const { id, title } = await create(page, 'anna', { 'index.html': '<h1>First</h1>' });
    const choose = async (text: string) => {
        await button(page, 'More').click();
        await page.getByRole('menuitem', { name: 'Upload a new version' }).click();
        const file = { name: 'index.html', mimeType: 'text/html', buffer: Buffer.from(`<h1>${text}</h1>`) };
        await page.getByLabel('Choose files').and(page.locator('input')).setInputFiles(file);
    };
    await page.goto(`/a/${id}`);
    await choose('Second');
    await button(page, 'Replace').click();
    await expect(report(page, title).getByRole('heading', { name: 'Second' })).toBeVisible();

    await choose('Fourth');
    await fill(page, 'anna', id, { 'index.html': '<h1>Third</h1>' });
    await button(page, 'Replace').click();
    await expect(page.getByText('version 3 by Anna Keller is the current one')).toBeVisible();
    await button(page, 'Cancel').click();
    await expect(report(page, title).getByRole('heading', { name: 'Third' })).toBeVisible();
});

test('files without a first page are chosen from a list', async ({ page }) => {
    await signInAs(page, 'anna');
    const files = {
        'Offer 50%.txt': 'Our offer',
        'plans/map.svg': '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="9"/>',
        'a.zip': 'PK',
        'numbers.csv': 'name;sum\nRent;3',
        // without the frame's rules it would run
        'page.xml': '<html xmlns="http://www.w3.org/1999/xhtml"><script>console.log("ran")</script></html>',
    };
    const { id, title } = await create(page, 'anna', files);
    const messages: string[] = [];
    page.on('console', (message) => messages.push(message.text()));
    await page.goto(`/a/${id}`);
    const list = page.getByRole('navigation', { name: 'Files' });
    await list.getByRole('button', { name: 'Offer 50%.txt' }).click();
    await expect(report(page, title).getByText('Our offer')).toBeVisible();
    await list.getByRole('button', { name: 'numbers.csv' }).click();
    await expect(report(page, title).getByText('Rent;3')).toBeVisible();
    await list.getByRole('button', { name: 'page.xml' }).click();
    await expect(report(page, title).getByText('console.log("ran")')).toBeVisible();
    expect(messages).not.toContain('ran');
    await list.getByRole('button', { name: 'plans/map.svg' }).click();
    await expect(page.getByRole('img', { name: 'plans/map.svg' })).toBeVisible();
    await list.getByRole('button', { name: 'a.zip' }).click();
    await expect(page.getByText('Lighttable does not show this kind of file.')).toBeVisible();

    const download = page.waitForEvent('download');
    await page.getByRole('link', { name: 'Download all' }).click();
    expect((await download).suggestedFilename()).toBe(`${title}.zip`);
});

test('a reader finds the files behind the first page', async ({ page }) => {
    await signInAs(page, 'ben');
    const files = { 'index.html': '<h1>Start</h1>', 'notes.txt': 'The notes' };
    const { id, title } = await create(page, 'anna', files);
    await share(page, 'anna', id, { kind: 'person', id: 'ben', right: 'read' });
    await page.goto(`/a/${id}`);
    await button(page, 'More').click();
    await expect(page.getByRole('menuitem')).toHaveText(['Show all files']);
    await page.getByRole('menuitem').click();
    const list = page.getByRole('navigation', { name: 'Files' });
    await expect(list.getByRole('button', { name: 'index.html' })).toHaveAttribute('aria-current', 'true');
    await list.getByRole('button', { name: 'notes.txt' }).click();
    await expect(report(page, title).getByText('The notes')).toBeVisible();
});

test('an artifact is renamed, extended and deleted', async ({ page }) => {
    await signInAs(page, 'anna');
    const { id } = await create(page, 'anna', { 'index.html': '<h1>Short</h1>' });
    const choose = async (name: string) => {
        await button(page, 'More').click();
        await page.getByRole('menuitem', { name }).click();
    };
    await page.goto(`/a/${id}`);
    const title = uniqueTitle();
    await choose('Rename');
    await page.getByLabel('Title').fill(title);
    await button(page, 'Save').click();
    await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();

    await choose('Extend');
    await page.getByLabel('Keep for').selectOption('24 hours');
    await page.getByRole('alertdialog').getByRole('button', { name: 'Extend' }).click();
    await expect(page.getByRole('alertdialog')).toBeHidden();
    const { expires_at } = await send(page, 'anna', 'GET', `/artifacts/${id}`);
    expect(new Date(expires_at).getTime() - Date.now()).toBeLessThan(25 * 60 * 60 * 1000);

    await choose('Delete');
    await button(page, 'Delete for good').click();
    await expect(page).toHaveURL('/');
    await page.goto(`/a/${id}`);
    await expect(page.getByRole('heading', { name: 'This artifact was deleted' })).toBeVisible();
});

test('a PDF is shown by the browser', async ({ page, browserName }) => {
    await signInAs(page, 'anna');
    const pdf =
        '%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>endobj\ntrailer<</Root 1 0 R>>';
    const { id, title } = await create(page, 'anna', { 'contract.pdf': Buffer.from(pdf) });
    // without a window Chromium and WebKit hand a PDF to the downloads
    const loaded = page.waitForResponse((response) => response.url().endsWith('/contract.pdf'));
    await page.goto(`/a/${id}`);
    const response = await loaded;
    expect(response.headers()['content-type']).toBe('application/pdf');
    expect(response.headers()['content-disposition'] ?? 'inline').toMatch(/^inline/);
    if (browserName === 'firefox') {
        await expect(report(page, title).locator('.page')).toBeVisible();
    }
});
