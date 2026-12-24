import { Button, makeStyles, Subtitle1, tokens } from '@fluentui/react-components';
import { DismissRegular } from '@fluentui/react-icons';
import { type ReactNode, useId } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { NARROW } from '../ui/DataTable.tsx';

const useStyles = makeStyles({
    panel: {
        flex: '0 0 400px',
        boxSizing: 'border-box',
        padding: '20px 24px 32px',
        overflowY: 'auto',
        backgroundColor: tokens.colorNeutralBackground1,
        borderLeft: `1px solid ${tokens.colorNeutralStroke2}`,
        // on a phone there is no room beside the report
        [NARROW]: { position: 'absolute', inset: 0, zIndex: 1, padding: '16px', borderLeftStyle: 'none' },
    },
    head: { display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: '16px' },
    body: { display: 'flex', flexDirection: 'column', gap: '16px' },
});

type Props = { title: string; onClose: () => void; children: ReactNode };

export function SidePanel({ title, onClose, children }: Props) {
    const styles = useStyles();
    const { texts } = useWords();
    const titleId = useId();
    return (
        <aside
            className={styles.panel}
            aria-labelledby={titleId}
            onKeyDown={(event) => {
                // a list or a menu inside closes itself first
                if (event.key === 'Escape' && !event.defaultPrevented) {
                    onClose();
                }
            }}
        >
            <div className={styles.head}>
                <Subtitle1 as="h2" id={titleId}>
                    {title}
                </Subtitle1>
                <Button
                    autoFocus
                    appearance="subtle"
                    icon={<DismissRegular />}
                    aria-label={texts.common.close}
                    onClick={onClose}
                />
            </div>
            <div className={styles.body}>{children}</div>
        </aside>
    );
}
