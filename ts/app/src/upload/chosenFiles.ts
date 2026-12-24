// The files somebody chose or dropped, with the paths they get in the artifact.

import type { Limits } from '@this/lighttable-api/types.ts';
import type { Texts } from '../language/en.ts';
import type { Formats } from '../language/formats.ts';

export type ChosenFile = { path: string; file: File };

export type Selection = {
    /** The name of the folder, or of the only file. */
    name: string;
    isFolder: boolean;
    files: ChosenFile[];
};

/** What the systems of the people who upload leave in folders by themselves. */
const LEFTOVERS = ['.DS_Store', 'Thumbs.db', 'desktop.ini'];
const START = 'index.html';

function nameOf(path: string): string {
    return path.slice(path.lastIndexOf('/') + 1);
}

/** A folder that contains everything else gives its name instead of a part of every path. */
export function toSelection(all: ChosenFile[]): Selection | undefined {
    const files = all.filter(({ path }) => !LEFTOVERS.includes(nameOf(path)));
    const first = files[0];
    if (first === undefined) {
        return undefined;
    }
    const [top = ''] = first.path.split('/');
    const isOneFolder = files.every(({ path }) => path.startsWith(`${top}/`));
    if (isOneFolder) {
        const inside = files.map(({ path, file }) => ({ path: path.slice(top.length + 1), file }));
        return { name: top, isFolder: true, files: inside };
    }
    return { name: files.length === 1 ? first.path : '', isFolder: false, files };
}

/** From a file field; for a folder the browser gives the paths, too. */
export function fromField(list: FileList): ChosenFile[] {
    return [...list].map((file) => ({ path: file.webkitRelativePath || file.name, file }));
}

function fileOf(entry: FileSystemFileEntry): Promise<File> {
    return new Promise((resolve, reject) => entry.file(resolve, reject));
}

function isFile(entry: FileSystemEntry): entry is FileSystemFileEntry {
    return entry.isFile;
}

function isDirectory(entry: FileSystemEntry): entry is FileSystemDirectoryEntry {
    return entry.isDirectory;
}

/** The entries of a folder come in parts, until an empty one. */
async function entriesOf(directory: FileSystemDirectoryEntry): Promise<FileSystemEntry[]> {
    const reader = directory.createReader();
    const entries: FileSystemEntry[] = [];
    for (;;) {
        const part = await new Promise<FileSystemEntry[]>((resolve, reject) => reader.readEntries(resolve, reject));
        if (part.length === 0) {
            return entries;
        }
        entries.push(...part);
    }
}

async function walk(entry: FileSystemEntry, parent: string): Promise<ChosenFile[]> {
    const path = parent + entry.name;
    if (isFile(entry)) {
        return [{ path, file: await fileOf(entry) }];
    }
    if (!isDirectory(entry)) {
        return [];
    }
    const inside = await Promise.all((await entriesOf(entry)).map((child) => walk(child, `${path}/`)));
    return inside.flat();
}

/** From something that was dropped. The browser forgets the data as soon as the event is over. */
export async function fromDrop({ items, files }: DataTransfer): Promise<ChosenFile[]> {
    const entries = [...items].flatMap((item) => item.webkitGetAsEntry() ?? []);
    if (entries.length === 0) {
        return fromField(files);
    }
    return (await Promise.all(entries.map((entry) => walk(entry, '')))).flat();
}

export function totalBytes({ files }: Selection): number {
    return files.reduce((sum, { file }) => sum + file.size, 0);
}

/** What the artifact opens with, by the rules of the server. */
export function startOf({ files }: Selection): string | undefined {
    const paths = files.map(({ path }) => path);
    const [first = ''] = paths;
    if (paths.length === 1) {
        return first;
    }
    const folder = first.slice(0, first.indexOf('/') + 1);
    const isOneFolder = paths.every((path) => path.startsWith(folder));
    const index = [START, ...(isOneFolder ? [folder + START] : [])].find((path) => paths.includes(path));
    if (index !== undefined) {
        return index;
    }
    const pages = paths.filter((path) => !path.includes('/') && /\.html?$/i.test(path));
    return pages.length === 1 ? pages[0] : undefined;
}

/** "Report November" for "Report November.pdf". */
export function titleOf({ name, isFolder }: Selection): string {
    return isFolder ? name : name.replace(/(?<=.)\.[^.]+$/, '');
}

/** Why the server would refuse it, before anything is sent. */
export function problemOf(selection: Selection, limits: Limits, { upload }: Texts, formats: Formats) {
    if (selection.files.length > limits.files) {
        return upload.tooManyFiles(limits.files);
    }
    const paths = new Set<string>();
    for (const { path } of selection.files) {
        if (paths.has(path)) {
            return upload.twice(path);
        }
        paths.add(path);
    }
    const large = selection.files.find(({ file }) => file.size > limits.file_bytes);
    if (large !== undefined) {
        return upload.fileTooLarge(large.path, formats.bytes(limits.file_bytes));
    }
    return totalBytes(selection) > limits.artifact_bytes
        ? upload.tooLarge(formats.bytes(limits.artifact_bytes))
        : undefined;
}
