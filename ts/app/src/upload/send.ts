// Brings chosen files to an upload link.

import { answer } from '@this/lighttable-api/client.ts';
import { toApiError, UnreachableError } from '@this/lighttable-api/error.ts';
import { api } from '../api.ts';
import type { ChosenFile, Selection } from './chosenFiles.ts';
import { totalBytes } from './chosenFiles.ts';

/** So many files are on their way at the same time. */
const PARALLEL = 4;
/** How often a file is sent before the upload fails, and how long it waits in between unless the server says so. */
const TRIES = 5;
const PAUSE_SECONDS = 2;

type OnProgress = (sentBytes: number) => void;

function bodyOf(request: XMLHttpRequest): unknown {
    try {
        return JSON.parse(request.responseText);
    } catch {
        return undefined;
    }
}

/** The server has no room for the file now, or hung up on it, as it does when it answers before it read the file. */
class SendAgain extends Error {
    readonly seconds: number;

    constructor(cause: Error, seconds = PAUSE_SECONDS) {
        super(cause.message, { cause });
        this.seconds = seconds;
    }
}

/** One file; `fetch` cannot say how much of it has been sent. */
function putOnce(address: string, file: File, signal: AbortSignal, onProgress: OnProgress): Promise<void> {
    return new Promise((resolve, reject) => {
        const request = new XMLHttpRequest();
        const stop = () => request.abort();
        request.upload.onprogress = ({ loaded }) => onProgress(loaded);
        request.onload = () => {
            if (request.status >= 200 && request.status < 300) {
                onProgress(file.size);
                resolve();
                return;
            }
            const error = toApiError(request.status, bodyOf(request));
            if (request.status !== 503) {
                reject(error);
                return;
            }
            const seconds = Number(request.getResponseHeader('Retry-After') ?? Number.NaN);
            reject(new SendAgain(error, Number.isFinite(seconds) ? seconds : undefined));
        };
        request.onerror = () => reject(new SendAgain(new UnreachableError(undefined)));
        request.onabort = () => reject(signal.reason);
        request.onloadend = () => signal.removeEventListener('abort', stop);
        request.open('PUT', address);
        signal.addEventListener('abort', stop);
        if (signal.aborted) {
            stop();
            reject(signal.reason);
            return;
        }
        request.send(file);
    });
}

function pause(seconds: number, signal: AbortSignal): Promise<void> {
    return new Promise((resolve, reject) => {
        signal.throwIfAborted();
        const stop = () => {
            clearTimeout(timer);
            reject(signal.reason);
        };
        const timer = setTimeout(() => {
            signal.removeEventListener('abort', stop);
            resolve();
        }, seconds * 1000);
        signal.addEventListener('abort', stop, { once: true });
    });
}

async function put(address: string, file: File, signal: AbortSignal, onProgress: OnProgress): Promise<void> {
    for (let tries = 1; ; tries += 1) {
        try {
            return await putOnce(address, file, signal, onProgress);
        } catch (error) {
            if (!(error instanceof SendAgain)) {
                throw error;
            }
            if (tries === TRIES) {
                throw error.cause;
            }
            onProgress(0);
            await pause(error.seconds, signal);
        }
    }
}

function encoded(path: string): string {
    return path.split('/').map(encodeURIComponent).join('/');
}

/** All files to the link, some at a time; the first failure stops the others. */
async function putAll(link: string, files: ChosenFile[], outer: AbortSignal, onProgress: OnProgress) {
    const failed = new AbortController();
    const signal = AbortSignal.any([outer, failed.signal]);
    const sent = new Map<string, number>();
    const waiting = files.values();
    const work = async () => {
        for (const { path, file } of waiting) {
            await put(`${link}/files/${encoded(path)}`, file, signal, (bytes) => {
                sent.set(path, bytes);
                onProgress([...sent.values()].reduce((sum, part) => sum + part, 0));
            });
        }
    };
    try {
        await Promise.all(Array.from({ length: PARALLEL }, work));
    } catch (error) {
        failed.abort(error);
        throw error;
    }
}

type Upload = { id: string; basedOn?: number; selection: Selection; signal: AbortSignal; onProgress: OnProgress };

/** Fills a new version of an artifact and makes it the current one. */
export async function upload({ id, basedOn, selection, signal, onProgress }: Upload): Promise<void> {
    const body = { direction: 'upload', based_on: basedOn, keep_files: false } as const;
    const { url } = await answer(api.POST('/v1/artifacts/{id}/links', { params: { path: { id } }, body, signal }));
    // the page may be served from another address, like that of the development server
    const link = new URL(url).pathname;
    await putAll(link, selection.files, signal, onProgress);
    await complete(link, selection, signal);
}

async function complete(link: string, selection: Selection, signal: AbortSignal, isLast = false): Promise<void> {
    const counted = { files: selection.files.length, bytes: totalBytes(selection) };
    const headers = { 'Content-Type': 'application/json' };
    let response: Response;
    try {
        response = await fetch(`${link}/complete`, { method: 'POST', headers, body: JSON.stringify(counted), signal });
    } catch (error) {
        if (!(error instanceof TypeError)) {
            throw error;
        }
        if (isLast) {
            throw new UnreachableError(error);
        }
        // only the answer may have been lost; completing twice changes nothing
        return complete(link, selection, signal, true);
    }
    if (!response.ok) {
        throw toApiError(response.status, await response.json().catch(() => undefined));
    }
}
