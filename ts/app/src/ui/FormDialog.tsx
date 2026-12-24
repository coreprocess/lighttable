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
import { useMutation } from '@tanstack/react-query';
import type { ReactElement, ReactNode } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { ErrorMessage } from './ErrorMessage.tsx';

const useStyles = makeStyles({
    content: { display: 'flex', flexDirection: 'column', gap: '16px', padding: '8px 0 16px' },
    danger: {
        backgroundColor: tokens.colorStatusDangerBackground3,
        ':hover': { backgroundColor: tokens.colorStatusDangerBackground3Hover },
        ':hover:active': { backgroundColor: tokens.colorStatusDangerBackground3Pressed },
    },
});

type Props<T> = {
    title: string;
    submitLabel: string;
    submitIcon?: ReactElement;
    /** Something is lost for good. */
    isDanger?: boolean;
    submit: () => Promise<T>;
    onDone?: (result: T) => void;
    onClose: () => void;
    children: ReactNode;
};

/** A form or a question in a dialog. It stays open, with the error, when the server refuses. */
export function FormDialog<T>(props: Props<T>) {
    const { title, submitLabel, submitIcon, isDanger, submit, onDone, onClose, children } = props;
    const styles = useStyles();
    const { texts } = useWords();
    const run = useMutation({
        mutationFn: submit,
        onSuccess: (result) => {
            onClose();
            onDone?.(result);
        },
    });
    return (
        <Dialog modalType="alert" open onOpenChange={onClose}>
            <DialogSurface>
                <form
                    onSubmit={(event) => {
                        event.preventDefault();
                        // not to the form behind it, when the dialog was opened from one
                        event.stopPropagation();
                        run.mutate();
                    }}
                >
                    <DialogBody>
                        <DialogTitle>{title}</DialogTitle>
                        <DialogContent className={styles.content}>
                            {children}
                            <ErrorMessage error={run.error} />
                        </DialogContent>
                        <DialogActions>
                            <Button onClick={onClose}>{texts.common.cancel}</Button>
                            <Button
                                appearance="primary"
                                type="submit"
                                icon={submitIcon}
                                className={isDanger ? styles.danger : undefined}
                                disabled={run.isPending}
                            >
                                {submitLabel}
                            </Button>
                        </DialogActions>
                    </DialogBody>
                </form>
            </DialogSurface>
        </Dialog>
    );
}
