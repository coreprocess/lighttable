import { expect, test } from 'vitest';
import { downloadAddress, fileAddress, toRequest, viewerOf } from './viewer.ts';

test('the media type says how a file is shown', () => {
    expect(viewerOf('text/html')).toBe('page');
    expect(viewerOf('text/csv')).toBe('page');
    expect(viewerOf('application/json')).toBe('page');
    expect(viewerOf('application/pdf')).toBe('document');
    expect(viewerOf('image/svg+xml')).toBe('image');
    expect(viewerOf('application/zip')).toBeUndefined();
});

test('names with special characters keep their place in the address', () => {
    expect(fileAddress('/content/t/', 'a b/50%?#.html')).toBe('/content/t/files/a%20b/50%25%3F%23.html');
    expect(downloadAddress('/content/t/', 'a')).toBe('/content/t/files/a?download');
});

test('a report can ask for two things only', () => {
    const open = (url: unknown) => toRequest({ type: 'lighttable:open', url });
    expect(open('https://example.com/a')).toMatchObject({ type: 'open' });
    expect(open('mailto:ops@example.com')).toMatchObject({ type: 'open' });
    expect(open('javascript:alert(1)')).toBeUndefined();
    expect(open('/relative')).toBeUndefined();
    expect(open(7)).toBeUndefined();
    expect(toRequest({ type: 'lighttable:save', path: 'a.csv' })).toEqual({ type: 'save', path: 'a.csv' });
    expect(toRequest({ type: 'something else' })).toBeUndefined();
    expect(toRequest('lighttable:open')).toBeUndefined();
    expect(toRequest(null)).toBeUndefined();
});
