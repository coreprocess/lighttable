import { Button, makeStyles, Spinner } from '@fluentui/react-components';
import { answer } from '@this/lighttable-api/client.ts';
import type { Me } from '@this/lighttable-api/types.ts';
import { type ReactNode, useEffect, useState } from 'react';
import { api, setTokenSource } from '../api.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { ErrorMessage } from '../ui/ErrorMessage.tsx';
import { SignInContext } from './SignInContext.ts';
import { identify, type SignIn, startSignIn } from './signIn.ts';

const useStyles = makeStyles({
    page: {
        minHeight: '100vh',
        boxSizing: 'border-box',
        padding: '24px',
        display: 'grid',
        placeContent: 'center',
        justifyItems: 'center',
        gap: '16px',
    },
    actions: { display: 'flex', flexWrap: 'wrap', gap: '8px' },
});

/** Empty until something is known, and while the browser is on its way to the sign-in page. */
type State = { signIn?: SignIn; me?: Me; hasMcp?: boolean; error?: unknown };

/** Finds out who is in front of the screen before anything else is loaded. */
async function enter(): Promise<State> {
    let signIn: SignIn | undefined;
    try {
        const config = await answer(api.GET('/v1/sign-in'));
        signIn = await startSignIn(config.sign_in);
        if (signIn === undefined) {
            return {};
        }
        setTokenSource(signIn.accessToken);
        const me = await identify(signIn, () => answer(api.GET('/v1/me')));
        return { signIn, me, hasMcp: config.has_mcp };
    } catch (error) {
        return { signIn, error };
    }
}

// once per page, not per mount: the answer in the address can be redeemed only once
const entered = enter();

export function SignInGate({ children }: { children: ReactNode }) {
    const styles = useStyles();
    const { texts } = useWords();
    const [{ signIn, me, hasMcp = false, error }, setState] = useState<State>({});

    useEffect(() => {
        entered.then(setState);
    }, []);

    if (signIn !== undefined && me !== undefined) {
        return <SignInContext value={{ signIn, me, hasMcp }}>{children}</SignInContext>;
    }
    return (
        <main className={styles.page}>
            {error === undefined ? (
                <Spinner label={texts.signIn.running} />
            ) : (
                <>
                    <ErrorMessage error={error} title={texts.signIn.failed} />
                    <div className={styles.actions}>
                        <Button onClick={() => window.location.reload()}>{texts.common.tryAgain}</Button>
                        {signIn !== undefined && signIn.people.length === 0 && (
                            <Button onClick={() => signIn.switchAccount()}>{texts.signIn.anotherAccount}</Button>
                        )}
                    </div>
                </>
            )}
        </main>
    );
}
