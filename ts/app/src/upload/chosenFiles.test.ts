import { expect, test } from 'vitest';
import { en } from '../language/en.ts';
import { createFormats } from '../language/formats.ts';
import { type ChosenFile, problemOf, startOf, titleOf, toSelection } from './chosenFiles.ts';

const file = (path: string, size = 1): ChosenFile => ({ path, file: new File(['x'.repeat(size)], path) });
const paths = (all: ChosenFile[]) => toSelection(all)?.files.map(({ path }) => path);

test('a folder gives its name instead of a part of every path', () => {
    const report = toSelection([file('report/index.html'), file('report/img/a.png'), file('report/.DS_Store')]);
    expect(report).toMatchObject({ name: 'report', isFolder: true });
    expect(report?.files.map(({ path }) => path)).toEqual(['index.html', 'img/a.png']);
    expect(report && startOf(report)).toBe('index.html');
});

test('what lies side by side keeps its paths', () => {
    expect(paths([file('a.pdf'), file('b/c.pdf')])).toEqual(['a.pdf', 'b/c.pdf']);
    expect(paths([file('a/c.pdf'), file('b/c.pdf')])).toEqual(['a/c.pdf', 'b/c.pdf']);
    expect(toSelection([file('Thumbs.db')])).toBeUndefined();
});

test('the page inside the only folder comes first, as on the server', () => {
    const start = (all: string[]) => startOf({ name: '', isFolder: true, files: all.map((path) => file(path)) });
    expect(start(['site/index.html', 'site/a.png'])).toBe('site/index.html');
    expect(start(['site/index.html', 'a.png'])).toBeUndefined();
    expect(start(['site/a.html', 'site/b.png'])).toBeUndefined();
    expect(start(['a.html', 'b.png'])).toBe('a.html');
});

test('the title comes from the name', () => {
    const title = (all: ChosenFile[]) => titleOf(toSelection(all) ?? { name: '?', isFolder: false, files: [] });
    expect(title([file('Plan 2.0.pdf')])).toBe('Plan 2.0');
    expect(title([file('.profile')])).toBe('.profile');
    expect(title([file('v1.2/a')])).toBe('v1.2');
    expect(title([file('a'), file('b')])).toBe('');
});

test('what is too much is noticed before anything is sent', () => {
    const problem = (all: ChosenFile[]) =>
        problemOf(
            { name: '', isFolder: false, files: all },
            { files: 2, file_bytes: 10, artifact_bytes: 15 },
            en,
            createFormats('en-GB')
        );
    expect(problem([file('a', 10), file('b', 5)])).toBeUndefined();
    expect(problem([file('a'), file('b'), file('c')])).toBe(en.upload.tooManyFiles(2));
    expect(problem([file('a', 11)])).toContain('“a” is too large');
    expect(problem([file('a', 10), file('b', 6)])).toContain('Together');
    expect(problem([file('a'), file('a')])).toBe(en.upload.twice('a'));
});
