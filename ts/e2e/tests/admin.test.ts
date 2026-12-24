import { button, create, expect, send, share, signInAs, test } from './helpers.ts';

test('an admin finds, transfers and deletes what belongs to others', async ({ page }) => {
    await signInAs(page, 'dana');
    const { id, title } = await create(page, 'anna', { 'index.html': '<h1>Secret</h1>' });
    await share(page, 'anna', id, { kind: 'person', id: 'ben', right: 'read' });
    await page.goto('/');
    await page.getByRole('link', { name: 'Administration' }).click();
    await expect(page.getByRole('heading', { name: 'All artifacts' })).toBeVisible();
    await page.getByRole('searchbox', { name: 'Search by title' }).fill(title);
    const row = page.getByRole('row').filter({ hasText: title });
    await expect(row.getByRole('cell', { name: 'Anna Keller 1 more with access' })).toBeVisible();
    await expect(row.getByRole('link')).toHaveCount(0);

    await row.getByRole('button', { name: 'Transfer' }).click();
    const dialog = page.getByRole('alertdialog');
    await dialog.getByRole('combobox', { name: 'New person' }).fill('carla');
    await page.getByRole('option', { name: 'Carla Stein' }).click();
    await dialog.getByRole('button', { name: 'Transfer' }).click();
    await expect(dialog.getByText('Give a reason.')).toBeVisible();
    await dialog.getByLabel('Reason for the log').fill('A test');
    await dialog.getByRole('button', { name: 'Transfer' }).click();
    await expect(row.getByRole('cell', { name: /Anna Keller and Carla Stein/ })).toBeVisible();
    expect(await send(page, 'carla', 'GET', `/artifacts/${id}`)).toMatchObject({ right: 'edit' });

    await row.getByRole('button', { name: 'Delete' }).click();
    await dialog.getByLabel('Reason for the log').fill('A test');
    await button(page, 'Delete for good').click();
    await expect(page.getByText('No title contains this text.')).toBeVisible();
});

test('terms are changed by admins only', async ({ page, browserName }) => {
    // everybody shares them, so only one browser changes them
    test.skip(browserName !== 'chromium');
    await signInAs(page, 'dana');
    const before = await send(page, 'dana', 'GET', '/terms');
    await page.goto('/admin/terms');
    await page.getByLabel('Private artifacts of agents').fill('12');
    await button(page, 'Save').click();
    await expect(page.getByText('Saved').first()).toBeVisible();
    expect(await send(page, 'anna', 'GET', '/terms')).toEqual({ ...before, private_hours: 12 });
    await send(page, 'dana', 'PUT', '/admin/terms', before);
});

test('others do not see the administration', async ({ page }) => {
    await signInAs(page, 'anna');
    await page.goto('/admin');
    await expect(page.getByText('This is for administrators.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Administration' })).toBeHidden();
});
