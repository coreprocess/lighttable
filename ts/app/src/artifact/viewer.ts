// How a file is shown, by its media type.

/**
 * `page` is anything the browser shows in an isolated frame, `document` a PDF, whose viewer does not start in one.
 */
export type Viewer = 'page' | 'document' | 'image' | 'video' | 'audio';

export function viewerOf(mediaType: string): Viewer | undefined {
    if (mediaType === 'application/pdf') {
        return 'document';
    }
    const kind = mediaType.split('/')[0];
    if (kind === 'image' || kind === 'video' || kind === 'audio') {
        return kind;
    }
    return kind === 'text' || mediaType === 'application/json' ? 'page' : undefined;
}

export function fileAddress(base: string, path: string): string {
    return `${base}files/${path.split('/').map(encodeURIComponent).join('/')}`;
}

export function downloadAddress(base: string, path: string): string {
    return `${fileAddress(base, path)}?download`;
}

/** What a report asks for; anything else it sends is ignored. */
export type Request = { type: 'open'; url: URL } | { type: 'save'; path: string };

const OPENED = ['http:', 'https:', 'mailto:'];

export function toRequest(data: unknown): Request | undefined {
    if (typeof data !== 'object' || data === null || !('type' in data)) {
        return undefined;
    }
    if (data.type === 'lighttable:save' && 'path' in data && typeof data.path === 'string') {
        return { type: 'save', path: data.path };
    }
    if (data.type === 'lighttable:open' && 'url' in data && typeof data.url === 'string') {
        const url = URL.parse(data.url);
        return url !== null && OPENED.includes(url.protocol) ? { type: 'open', url } : undefined;
    }
    return undefined;
}
