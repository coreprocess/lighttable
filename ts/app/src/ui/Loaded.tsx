import { Button, makeStyles, Spinner } from '@fluentui/react-components';
import type { ReactNode } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { ErrorMessage } from './ErrorMessage.tsx';

const useStyles = makeStyles({ waiting: { padding: '32px' } });

type Query<T> = { data: T | undefined; error: unknown; refetch: () => unknown };

/** Shows what a query brought, or why it brought nothing. */
export function Loaded<T>({ query, children }: { query: Query<T>; children: (data: T) => ReactNode }) {
    const styles = useStyles();
    const { texts } = useWords();
    const { data, error } = query;
    const again = <Button onClick={() => query.refetch()}>{texts.common.tryAgain}</Button>;
    const failure = <ErrorMessage error={error} actions={again} />;
    if (data !== undefined) {
        return (
            <>
                {failure}
                {children(data)}
            </>
        );
    }
    return error === null ? <Spinner className={styles.waiting} label={texts.common.loading} /> : failure;
}
