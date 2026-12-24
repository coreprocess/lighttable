import { makeStyles, mergeClasses, tokens } from '@fluentui/react-components';
import type { ReactNode } from 'react';

const useStyles = makeStyles({
    root: { display: 'inline-block', maxWidth: '100%', verticalAlign: 'top' },
    line: { display: 'block' },
    second: { color: tokens.colorNeutralForeground2 },
});

/** A value and, quieter, what belongs to it. */
export function TwoLines({ first, second }: { first: ReactNode; second: ReactNode }) {
    const styles = useStyles();
    return (
        <span className={styles.root}>
            <span className={styles.line}>{first}</span>
            <span className={mergeClasses(styles.line, styles.second)}>{second}</span>
        </span>
    );
}
