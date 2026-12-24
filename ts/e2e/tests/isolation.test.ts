// What a report cannot do. Its scripts run, but they get to nothing outside of the artifact.

import { create, expect, report, signInAs, test } from './helpers.ts';

const page_ = (script: string) => `<!doctype html><title>Report</title><body><p id="out">waiting</p><script>
const out = (text) => { document.getElementById('out').textContent = text; };
const attempt = async (act) => { try { return 'allowed: ' + (await act()); } catch { return 'refused'; } };
${script}
</script>`;

test('a report reads nothing of the person who looks at it', async ({ page }) => {
    await signInAs(page, 'anna');
    const script = `(async () => {
        const results = {
            parent: await attempt(() => parent.document.title),
            cookies: await attempt(() => document.cookie),
            storage: await attempt(() => localStorage.length),
            api: await attempt(async () => (await fetch('/v1/me')).status),
            elsewhere: await attempt(async () => (await fetch('https://example.com/?secret')).status),
            own: await attempt(async () => (await fetch('data.json')).json().then(({ sum }) => sum)),
        };
        out(JSON.stringify(results));
    })();`;
    const files = { 'index.html': page_(script), 'data.json': '{"sum": 3}' };
    const { id, title } = await create(page, 'anna', files);
    await page.goto(`/a/${id}`);
    const out = report(page, title).locator('#out');
    await expect(out).not.toHaveText('waiting');
    expect(JSON.parse((await out.textContent()) ?? '')).toEqual({
        parent: 'refused',
        cookies: 'refused',
        storage: 'refused',
        api: 'refused',
        elsewhere: 'refused',
        own: 'allowed: 3',
    });
});

test('nothing leaves a report through pictures, forms or the address', async ({ page, context }) => {
    await signInAs(page, 'anna');
    const outside: string[] = [];
    await context.route('https://example.com/**', (route) => {
        outside.push(route.request().url());
        return route.fulfill({ body: 'outside' });
    });
    const script = `
        new Image().src = 'https://example.com/picture';
        navigator.sendBeacon?.('https://example.com/beacon');
        const form = document.body.appendChild(document.createElement('form'));
        form.action = 'https://example.com/form';
        form.submit();
        const style = document.head.appendChild(document.createElement('link'));
        style.rel = 'stylesheet';
        style.href = 'https://example.com/style';
        const save = document.createElement('a');
        save.href = 'https://example.com/save';
        save.download = 'x';
        save.dispatchEvent(new MouseEvent('click'));
        try { top.location = 'https://example.com/top'; } catch {}
        console.log('tried');
        location.href = 'https://example.com/frame';`;
    const { id } = await create(page, 'anna', { 'index.html': page_(script) });
    const tried = page.waitForEvent('console', (message) => message.text() === 'tried');
    await page.goto(`/a/${id}`);
    await tried;
    await page.waitForTimeout(1_000);
    expect(outside).toEqual([]);
    expect(new URL(page.url()).pathname).toBe(`/a/${id}`);
});

test('a link that leads out is shown before it is opened', async ({ page, context }) => {
    await signInAs(page, 'anna');
    await context.route('https://example.com/**', (route) => route.fulfill({ body: 'outside' }));
    const html = `<!doctype html><a href="https://example.com/guide?a=1">Guide</a>
        <a href="second.html">Next</a><a href="data.csv" download>Data</a><a href="javascript:alert(1)">Script</a>`;
    const files = { 'index.html': html, 'second.html': '<h1>Second page</h1>', 'data.csv': 'a;b' };
    const { id, title } = await create(page, 'anna', files);
    await page.goto(`/a/${id}`);
    const frame = report(page, title);

    await frame.getByRole('link', { name: 'Guide' }).click();
    const dialog = page.getByRole('alertdialog', { name: 'You are leaving Lighttable' });
    await expect(dialog.getByText('https://example.com/guide?a=1')).toBeVisible();
    await dialog.getByRole('button', { name: 'Back to the report' }).click();
    await expect(dialog).toBeHidden();
    await frame.getByRole('link', { name: 'Guide' }).click();
    const opened = context.waitForEvent('page');
    await dialog.getByRole('link', { name: 'Open the page' }).click();
    const other = await opened;
    await expect(other.getByText('outside')).toBeVisible();
    expect(await other.evaluate(() => [window.opener, document.referrer])).toEqual([null, '']);
    await other.close();

    const download = page.waitForEvent('download');
    await frame.getByRole('link', { name: 'Data' }).click();
    expect((await download).suggestedFilename()).toBe('data.csv');

    await frame.getByRole('link', { name: 'Next' }).click();
    await expect(frame.getByRole('heading', { name: 'Second page' })).toBeVisible();
});

test('a report that is opened alone runs no scripts', async ({ page, browserName }) => {
    await signInAs(page, 'anna');
    const html = '<h1>Alone</h1><script>console.log("ran")</script>';
    const { id } = await create(page, 'anna', { 'index.html': html });
    const ran = page.waitForEvent('console', (message) => message.text() === 'ran');
    await page.goto(`/a/${id}`);
    // in the frame it does
    await ran;
    const address = (await page.locator('iframe').getAttribute('src')) ?? '';
    const messages: string[] = [];
    page.on('console', (message) => messages.push(message.text()));

    const download = browserName === 'webkit' ? undefined : page.waitForEvent('download');
    // a download ends the navigation, which browsers report as an error
    await page.goto(address).catch(() => undefined);
    // WebKit shows it instead, without its scripts
    expect((await download)?.suggestedFilename() ?? 'index.html').toBe('index.html');
    await page.waitForTimeout(300);
    expect(messages).not.toContain('ran');
});
