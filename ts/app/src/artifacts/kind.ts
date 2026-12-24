// What an artifact is to people, by the file that is shown first.

import type { Version } from '@this/lighttable-api/types.ts';

export type Kind = 'report' | 'pdf' | 'image' | 'sheet' | 'file' | 'folder';

const KINDS: Record<string, Kind> = {
    html: 'report',
    htm: 'report',
    pdf: 'pdf',
    png: 'image',
    jpg: 'image',
    jpeg: 'image',
    gif: 'image',
    svg: 'image',
    webp: 'image',
    avif: 'image',
    xlsx: 'sheet',
    xls: 'sheet',
    ods: 'sheet',
    csv: 'sheet',
};

export function kindOfFile(path: string): Kind {
    const ending = /\.([^./]+)$/.exec(path)?.[1]?.toLowerCase() ?? '';
    return KINDS[ending] ?? 'file';
}

export function kindOf({ start_path }: Pick<Version, 'start_path'>): Kind {
    return start_path === null || start_path === undefined ? 'folder' : kindOfFile(start_path);
}
