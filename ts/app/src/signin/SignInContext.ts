import type { Me } from '@this/lighttable-api/types.ts';
import { createContext, useContext } from 'react';
import type { SignIn } from './signIn.ts';

type Person = {
    me: Me;
    signIn: SignIn;
    /** Whether local agents can connect to this installation. */
    hasMcp: boolean;
};

export const SignInContext = createContext<Person | undefined>(undefined);

export function usePerson(): Person {
    const person = useContext(SignInContext);
    if (person === undefined) {
        throw new Error('Nobody is signed in here.');
    }
    return person;
}
