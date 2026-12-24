import { makeStyles, mergeClasses, Title2, tokens } from '@fluentui/react-components';
import type { ReactNode } from 'react';

const useStyles = makeStyles({
    page: { maxWidth: '1240px', margin: '0 auto', padding: '32px clamp(16px, 3vw, 40px) 48px' },
    narrow: { maxWidth: '620px' },
    head: {
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: '12px 16px',
        marginBottom: '20px',
    },
    title: { margin: 0, lineHeight: tokens.lineHeightHero700 },
    body: { display: 'flex', flexDirection: 'column', gap: '16px' },
});

type Props = { title: string; actions?: ReactNode; before?: ReactNode; isNarrow?: boolean; children: ReactNode };

export function Page({ title, actions, before, isNarrow = false, children }: Props) {
    const styles = useStyles();
    return (
        <main className={mergeClasses(styles.page, isNarrow && styles.narrow)}>
            <title>{`${title} – Lighttable`}</title>
            {before}
            <div className={styles.head}>
                <Title2 as="h1" className={styles.title}>
                    {title}
                </Title2>
                {actions}
            </div>
            <div className={styles.body}>{children}</div>
        </main>
    );
}
