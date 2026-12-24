import { ApiError, SignInEndedError } from '@this/lighttable-api/error.ts';
import type { Me } from '@this/lighttable-api/types.ts';
import { expect, test, vi } from 'vitest';
import { identify, type SignIn } from './signIn.ts';

const limits = { file_bytes: 1, artifact_bytes: 1, files: 1 };
const ADA: Me = { id: 'ada', name: 'Ada', is_admin: false, limits };

const nothing = async () => undefined;

function person(isFresh: boolean) {
    const signIn = vi.fn(nothing);
    const signedIn = { people: [], isFresh, accessToken: nothing, signIn, switchAccount: nothing, signOut: nothing };
    return signedIn satisfies SignIn;
}

const refuse = (error: Error) => async () => {
    throw error;
};

test('whoever is signed in is known without signing in again', async () => {
    const signIn = person(false);
    expect(await identify(signIn, async () => ADA)).toEqual(ADA);
    expect(signIn.signIn).not.toHaveBeenCalled();
});

test('a sign-in that ended while the tab was open is renewed, but only once', async () => {
    const returning = person(false);
    expect(await identify(returning, refuse(new SignInEndedError()))).toBeUndefined();
    expect(returning.signIn).toHaveBeenCalledOnce();
    const refused = person(false);
    expect(await identify(refused, refuse(new ApiError(401, 'The token has expired.')))).toBeUndefined();
    expect(refused.signIn).toHaveBeenCalledOnce();
    const fresh = person(true);
    await expect(identify(fresh, refuse(new SignInEndedError()))).rejects.toThrow(SignInEndedError);
    expect(fresh.signIn).not.toHaveBeenCalled();
});

test('signing in again does not help an account that is refused', async () => {
    const signIn = person(false);
    const refused = new ApiError(403, 'Guests cannot use this.');
    await expect(identify(signIn, refuse(refused))).rejects.toBe(refused);
    expect(signIn.signIn).not.toHaveBeenCalled();
});
