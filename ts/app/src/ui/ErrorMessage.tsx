import {
    Button,
    MessageBar,
    MessageBarActions,
    MessageBarBody,
    MessageBarTitle,
    makeStyles,
} from '@fluentui/react-components';
import { ApiError, isSignInEnded, UnreachableError } from '@this/lighttable-api/error.ts';
import { type ReactNode, useContext } from 'react';
import type { Texts } from '../language/en.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { SignInContext } from '../signin/SignInContext.ts';

const useStyles = makeStyles({
    body: { whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' },
});

/** Something a page noticed by itself, or says better than the server; its text is in the person's language already. */
export class Hint extends Error {}

/** What went wrong in the person's language, and what the server says about it in English. */
function describe(error: unknown, { errors }: Texts): { text: string; detail?: string } {
    if (error instanceof Hint) {
        return { text: error.message };
    }
    if (isSignInEnded(error)) {
        return { text: errors.signInEnded };
    }
    if (error instanceof UnreachableError) {
        return { text: errors.unreachable };
    }
    if (error instanceof ApiError) {
        const text = error.kind === undefined ? undefined : errors.kinds[error.kind];
        return { text: text ?? errors.unknown, detail: error.message };
    }
    return { text: errors.unknown, detail: error instanceof Error ? error.message : String(error) };
}

type Props = { error: unknown; title?: string; actions?: ReactNode };

/** What went wrong. Shows nothing while there is no error. */
export function ErrorMessage({ error, title, actions }: Props) {
    const styles = useStyles();
    const { texts } = useWords();
    const signIn = useContext(SignInContext)?.signIn;
    if (error === null || error === undefined) {
        return null;
    }
    const { text, detail } = describe(error, texts);
    // leaving the page at once would lose what the person is doing, so they decide when to sign in again
    const signInAgain = isSignInEnded(error) ? signIn?.signIn : undefined;
    return (
        <MessageBar intent="error" layout="multiline" role="alert">
            <MessageBarBody className={styles.body}>
                {title !== undefined && <MessageBarTitle>{title}</MessageBarTitle>} {text}{' '}
                {detail !== undefined && <span lang="en">{detail}</span>}
            </MessageBarBody>
            {(actions !== undefined || signInAgain !== undefined) && (
                <MessageBarActions>
                    {signInAgain && <Button onClick={() => signInAgain()}>{texts.errors.signInAgain}</Button>}
                    {actions}
                </MessageBarActions>
            )}
        </MessageBar>
    );
}
