import {
    Button,
    Dialog,
    DialogActions,
    DialogBody,
    DialogContent,
    DialogSurface,
    DialogTitle,
    makeStyles,
    tokens,
} from '@fluentui/react-components';
import { OpenRegular } from '@fluentui/react-icons';
import { useWords } from '../language/LanguageContext.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';

const useStyles = makeStyles({
    content: { display: 'flex', flexDirection: 'column', gap: '16px', padding: '8px 0 16px' },
    address: {
        maxHeight: '30vh',
        overflow: 'auto',
        overflowWrap: 'anywhere',
        padding: '12px 14px',
        backgroundColor: tokens.colorNeutralBackground2,
        border: `1px solid ${tokens.colorNeutralStroke2}`,
        borderRadius: tokens.borderRadiusMedium,
    },
});

/** Shows where a link in a report leads before anything is opened: the address may carry what the report contains. */
export function ExternalLinkDialog({ target, onClose }: { target: URL; onClose: () => void }) {
    const styles = useStyles();
    const layout = useLayoutStyles();
    const { texts } = useWords();
    const { external } = texts;
    const { href, host } = target;
    const start = host === '' ? href.length : href.indexOf(host, href.indexOf('//') + 2);
    return (
        <Dialog modalType="alert" open onOpenChange={onClose}>
            <DialogSurface>
                <DialogBody>
                    <DialogTitle>{external.title}</DialogTitle>
                    <DialogContent className={styles.content}>
                        <span>{external.text}</span>
                        <div className={styles.address}>
                            {href.slice(0, start)}
                            <strong>{href.slice(start, start + host.length)}</strong>
                            {href.slice(start + host.length)}
                        </div>
                        <span className={layout.quiet}>{external.hint}</span>
                    </DialogContent>
                    <DialogActions fluid>
                        <Button onClick={onClose}>{external.back}</Button>
                        <Button
                            as="a"
                            appearance="primary"
                            icon={<OpenRegular />}
                            href={href}
                            target="_blank"
                            rel="noopener noreferrer"
                            onClick={onClose}
                        >
                            {external.open}
                        </Button>
                    </DialogActions>
                </DialogBody>
            </DialogSurface>
        </Dialog>
    );
}
