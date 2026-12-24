import { test as base, expect, type Page } from '@playwright/test';

/** People of `dev/people.json`; Dana is an admin. */
export type Name = 'anna' | 'ben' | 'carla' | 'dana';

export const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
export const uniqueTitle = () => `Report ${crypto.randomUUID()}`;

/** Every page of the test belongs to this person. */
export async function signInAs(page: Page, name: Name) {
    await page.addInitScript((id) => {
        // not in the frame of a report, which has no storage
        if (window.origin !== 'null') {
            sessionStorage.setItem('lighttable.person', id);
        }
    }, name);
}

/** Sends a request past the page. */
export async function send(
    page: Page,
    name: Name,
    method: 'GET' | 'POST' | 'PUT' | 'DELETE',
    path: string,
    data?: object
) {
    const headers = { Authorization: `Bearer dev:${name}` };
    const response = await page.request.fetch(`/v1${path}`, { method, data, headers });
    expect(response.ok(), `${method} ${path}: ${response.status()}`).toBe(true);
    return response.status() === 204 ? undefined : response.json();
}

type Files = Record<string, string | Buffer>;

/** Replaces the files of an artifact. */
export async function fill(page: Page, name: Name, id: string, files: Files) {
    const { current } = await send(page, name, 'GET', `/artifacts/${id}`);
    const wanted = { direction: 'upload', based_on: current?.number };
    const { url } = await send(page, name, 'POST', `/artifacts/${id}/links`, wanted);
    const link = new URL(url).pathname;
    for (const [path, data] of Object.entries(files)) {
        const headers = { 'Content-Type': 'application/octet-stream' };
        const put = await page.request.put(`${link}/files/${encodeURI(path)}`, { data, headers });
        expect(put.ok(), `PUT ${path}: ${put.status()}`).toBe(true);
    }
    const done = await page.request.post(`${link}/complete`, { data: { files: Object.keys(files).length } });
    expect(done.ok(), await done.text()).toBe(true);
}

export async function create(page: Page, name: Name, files: Files, title = uniqueTitle()) {
    const { id } = await send(page, name, 'POST', '/artifacts', { title });
    await fill(page, name, id, files);
    return { id: id as string, title };
}

export async function share(page: Page, name: Name, id: string, to: object) {
    await send(page, name, 'PUT', `/artifacts/${id}/grants`, to);
}

export const report = (page: Page, title: string) => page.frameLocator(`iframe[title="Content of ${title}"]`);

/** What WebKit reports as an error of the page, although nothing went wrong. */
const HARMLESS = [
    // a request ends because the person goes on to another page
    'due to access control checks.',
    'ResizeObserver loop completed with undelivered notifications.',
    // a report was refused what it must not do
    'The frame attempting navigation of the top-level window is sandboxed',
];

/** Fails when a script of a page throws. */
export const test = base.extend<{ quiet: undefined }>({
    quiet: [
        async ({ page }, use) => {
            const errors: string[] = [];
            page.on('pageerror', ({ message }) => {
                if (!HARMLESS.some((text) => message.includes(text))) {
                    errors.push(message);
                }
            });
            await use(undefined);
            expect(errors).toEqual([]);
        },
        { auto: true },
    ],
});

export { expect };
