import { type ClientOptions, createLighttableApi } from '@this/lighttable-api/client.ts';

const options: ClientOptions = { accessToken: async () => undefined };

/** Names where the token of every request comes from, as soon as someone signed in. */
export function setTokenSource(accessToken: ClientOptions['accessToken']) {
    options.accessToken = accessToken;
}

export const api = createLighttableApi(options);
