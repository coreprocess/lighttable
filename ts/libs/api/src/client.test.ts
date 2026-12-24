import { afterEach, expect, test, vi } from 'vitest';
import { answer, createLighttableApi } from './client.ts';
import { ApiError, isFinalError, UnreachableError } from './error.ts';

// Node's requests need a whole address
const baseUrl = 'https://lighttable.example.com';
const api = createLighttableApi({ accessToken: async () => 'token' });

afterEach(() => {
    vi.unstubAllGlobals();
});

test('a request without an answer is told from a mistake in the code', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
    const error = await answer(api.GET('/v1/me', { baseUrl })).catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(UnreachableError);
    expect(isFinalError(error)).toBe(false);
    const mistaken = createLighttableApi({
        accessToken: () => {
            throw new RangeError('x is undefined');
        },
    });
    await expect(mistaken.GET('/v1/me', { baseUrl })).rejects.toThrow('x is undefined');
});

test('a refusal keeps what the server says about it', async () => {
    const requests: Request[] = [];
    const error = { type: 'expired_error', message: 'It has expired.', ended_at: '2026-12-20T10:00:00Z' };
    vi.stubGlobal('fetch', async (request: Request) => {
        requests.push(request);
        return Response.json({ error }, { status: 410 });
    });
    const refused = await answer(api.GET('/v1/me', { baseUrl })).catch((reason: unknown) => reason);
    expect(refused).toBeInstanceOf(ApiError);
    expect(refused).toMatchObject({ kind: 'expired_error', message: 'It has expired.', endedAt: error.ended_at });
    expect(requests[0]?.headers.get('Authorization')).toBe('Bearer token');
});
