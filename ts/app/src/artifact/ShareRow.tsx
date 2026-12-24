import { Button, makeStyles, Select, tokens } from '@fluentui/react-components';
import { DismissRegular } from '@fluentui/react-icons';
import type { Right } from '@this/lighttable-api/types.ts';
import type { ReactNode } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';

const useStyles = makeStyles({
    row: { display: 'flex', alignItems: 'center', gap: '10px', minHeight: '52px' },
    picture: { display: 'flex', flexShrink: 0 },
    about: { flex: '1 1 0', minWidth: 0, overflowWrap: 'anywhere' },
    select: { flexShrink: 0, minWidth: '118px' },
    /** Where nothing can be changed, the text stands where the choice would end. */
    fixed: { flexShrink: 0, color: tokens.colorNeutralForeground2 },
});

type Props = {
    picture: ReactNode;
    name: string;
    detail?: string;
    right: Right;
    isDisabled: boolean;
    /** Without it, the right stays as it is. */
    onChange?: (right: Right) => void;
    onRemove?: () => void;
};

/** Somebody with access. */
export function ShareRow({ picture, name, detail, right, isDisabled, onChange, onRemove }: Props) {
    const styles = useStyles();
    const layout = useLayoutStyles();
    const { texts } = useWords();
    return (
        <li className={styles.row}>
            <span className={styles.picture} aria-hidden="true">
                {picture}
            </span>
            <span className={styles.about}>
                <div>{name}</div>
                {detail !== undefined && <div className={layout.small}>{detail}</div>}
            </span>
            {onChange === undefined ? (
                <span className={styles.fixed}>{texts.rights[right]}</span>
            ) : (
                <Select
                    className={styles.select}
                    aria-label={texts.share.rightOf(name)}
                    value={right}
                    disabled={isDisabled}
                    onChange={(_, { value }) => onChange(value === 'edit' ? 'edit' : 'read')}
                >
                    <option value="read">{texts.rights.read}</option>
                    <option value="edit">{texts.rights.edit}</option>
                </Select>
            )}
            {onRemove !== undefined && (
                <Button
                    appearance="subtle"
                    icon={<DismissRegular />}
                    aria-label={texts.share.removeName(name)}
                    disabled={isDisabled}
                    onClick={onRemove}
                />
            )}
        </li>
    );
}
