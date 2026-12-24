// Who uses the interface: somebody who signed in with Microsoft Entra ID, or, on a server for development, everybody.

import { isSignInEnded } from '@this/lighttable-api/error.ts';
import type { Me, OpenPerson, SignInMethod } from '@this/lighttable-api/types.ts';

export type SignIn = {
    /** Who one can be on a server for development; nobody where people sign in. */
    people: OpenPerson[];
    /** The person comes from the sign-in page right now. */
    isFresh: boolean;
    accessToken: () => Promise<string | undefined>;
    /** Goes to the sign-in page and comes back to this address. */
    signIn: () => Promise<void>;
    /** The same, with a choice of accounts. */
    switchAccount: () => Promise<void>;
    signOut: () => Promise<void>;
};

const CHOSEN = 'lighttable.person';
const nothing = async () => undefined;

/** Everyone says who they are; each tab can be somebody else. */
function openSignIn(people: OpenPerson[]): SignIn {
    const chosen = sessionStorage.getItem(CHOSEN);
    // another server at this address can have other people
    const id = (people.find((person) => person.id === chosen) ?? people[0])?.id;
    return {
        people,
        isFresh: false,
        accessToken: async () => (id === undefined ? undefined : `dev:${id}`),
        signIn: nothing,
        switchAccount: nothing,
        signOut: nothing,
    };
}

export function actAs(id: string) {
    sessionStorage.setItem(CHOSEN, id);
    window.location.assign('/');
}

/** The sign-in of this installation; nobody when the browser is on its way to the sign-in page. */
export async function startSignIn(method: SignInMethod): Promise<SignIn | undefined> {
    if (method.type === 'open') {
        return openSignIn(method.people);
    }
    const { startEntraSignIn } = await import('./entra.ts');
    return startEntraSignIn(method);
}

/**
 * Asks the server who signed in; nobody when the browser is on its way to the sign-in page. A browser tab remembers the
 * account for longer than the sign-in lasts. Whoever just came from the sign-in page is not sent there again: that
 * would never end.
 */
export async function identify(signIn: SignIn, me: () => Promise<Me>): Promise<Me | undefined> {
    try {
        return await me();
    } catch (error) {
        if (!isSignInEnded(error) || signIn.isFresh) {
            throw error;
        }
        await signIn.signIn();
        return undefined;
    }
}
