// What the pages read from the server.

import { infiniteQueryOptions, keepPreviousData, queryOptions } from '@tanstack/react-query';
import { answer } from '@this/lighttable-api/client.ts';
import { api } from './api.ts';

const PAGE = 50;
/** The files of an opened version can be loaded for eight hours. */
const SIGHT_MS = 7 * 60 * 60 * 1000;
export const SIGHT = 'sight';

const last = (page: { id: string }[]) => (page.length < PAGE ? undefined : page.at(-1)?.id);

export function artifactsQuery(view: 'mine' | 'shared', text: string) {
    return infiniteQueryOptions({
        queryKey: ['artifacts', view, text],
        queryFn: async ({ pageParam }) => {
            const query = { view, q: text, after: pageParam, limit: PAGE };
            const { data } = await answer(api.GET('/v1/artifacts', { params: { query } }));
            return data;
        },
        initialPageParam: undefined as string | undefined,
        getNextPageParam: last,
        placeholderData: keepPreviousData,
    });
}

export function overviewQuery(text: string, withoutPerson: boolean) {
    return infiniteQueryOptions({
        queryKey: ['overview', text, withoutPerson],
        queryFn: async ({ pageParam }) => {
            const query = { q: text, without_person: withoutPerson, after: pageParam, limit: PAGE };
            const { data } = await answer(api.GET('/v1/admin/artifacts', { params: { query } }));
            return data;
        },
        initialPageParam: undefined as string | undefined,
        getNextPageParam: last,
        placeholderData: keepPreviousData,
    });
}

export function artifactQuery(id: string) {
    return queryOptions({
        queryKey: ['artifact', id],
        queryFn: () => answer(api.GET('/v1/artifacts/{id}', { params: { path: { id } } })),
    });
}

/** Where the files of a version are. It stays the same while the page is open, so that a report is not loaded again. */
export function sightQuery(id: string, version: number) {
    return queryOptions({
        queryKey: [SIGHT, id, version],
        queryFn: () => answer(api.POST('/v1/artifacts/{id}/view', { params: { path: { id } }, body: { version } })),
        staleTime: SIGHT_MS,
        refetchInterval: SIGHT_MS,
    });
}

export function versionsQuery(id: string) {
    return queryOptions({
        queryKey: ['versions', id],
        queryFn: async () => {
            const { data } = await answer(api.GET('/v1/artifacts/{id}/versions', { params: { path: { id } } }));
            return data;
        },
    });
}

export function contactsQuery(id: string) {
    return queryOptions({
        queryKey: ['contacts', id],
        queryFn: async () => {
            const { data } = await answer(api.GET('/v1/artifacts/{id}/contacts', { params: { path: { id } } }));
            return data;
        },
    });
}

export const termsQuery = queryOptions({
    queryKey: ['terms'],
    queryFn: () => answer(api.GET('/v1/terms')),
});

export function directoryQuery(text: string) {
    return queryOptions({
        queryKey: ['directory', text],
        queryFn: () => answer(api.GET('/v1/directory', { params: { query: { q: text } } })),
        placeholderData: keepPreviousData,
    });
}
