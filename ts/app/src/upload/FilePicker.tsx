import { Button, makeStyles, mergeClasses, shorthands, Text, tokens } from '@fluentui/react-components';
import { DismissRegular, DocumentRegular, FolderRegular } from '@fluentui/react-icons';
import { type DragEvent, type RefObject, useRef, useState } from 'react';
import { KindPicture } from '../artifacts/KindPicture.tsx';
import { kindOf } from '../artifacts/kind.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { usePerson } from '../signin/SignInContext.ts';
import { ErrorMessage, Hint } from '../ui/ErrorMessage.tsx';
import { TwoLines } from '../ui/TwoLines.tsx';
import {
    type ChosenFile,
    fromDrop,
    fromField,
    problemOf,
    type Selection,
    startOf,
    toSelection,
    totalBytes,
} from './chosenFiles.ts';

const useStyles = makeStyles({
    zone: {
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        gap: '12px',
        padding: '28px 16px',
        backgroundColor: tokens.colorNeutralBackground2,
        border: `1px dashed ${tokens.colorNeutralStrokeAccessible}`,
        borderRadius: tokens.borderRadiusMedium,
    },
    over: { backgroundColor: tokens.colorBrandBackground2, ...shorthands.borderColor(tokens.colorBrandStroke1) },
    buttons: { display: 'flex', flexWrap: 'wrap', justifyContent: 'center', gap: '8px' },
    chosen: {
        display: 'flex',
        alignItems: 'center',
        gap: '14px',
        padding: '10px 12px',
        border: `1px solid ${tokens.colorNeutralStroke2}`,
        borderRadius: tokens.borderRadiusMedium,
    },
    name: { flex: '1 1 0', minWidth: 0, overflowWrap: 'anywhere' },
});

type Props = { selection?: Selection; isDisabled: boolean; onSelect: (selection: Selection | undefined) => void };

/** Files or a folder, dropped or chosen. */
export function FilePicker({ selection, isDisabled, onSelect }: Props) {
    const styles = useStyles();
    const { texts, formats } = useWords();
    const { me } = usePerson();
    const [isOver, setIsOver] = useState(false);
    const [problem, setProblem] = useState<unknown>();
    const files = useRef<HTMLInputElement>(null);
    const folder = useRef<HTMLInputElement>(null);

    const take = async (chosen: Promise<ChosenFile[]> | ChosenFile[]) => {
        setProblem(undefined);
        try {
            const taken = toSelection(await chosen);
            const reason = taken && problemOf(taken, me.limits, texts, formats);
            if (reason !== undefined) {
                setProblem(new Hint(reason));
                // the one before is not what the person wants any more
                onSelect(undefined);
            } else if (taken !== undefined) {
                onSelect(taken);
            }
        } catch (error) {
            setProblem(error);
        }
    };
    const drop = (event: DragEvent) => {
        event.preventDefault();
        setIsOver(false);
        if (!isDisabled) {
            take(fromDrop(event.dataTransfer));
        }
    };
    const field = (input: RefObject<HTMLInputElement | null>, isFolder: boolean) => (
        <input
            ref={input}
            type="file"
            hidden
            multiple
            webkitdirectory={isFolder ? '' : undefined}
            aria-label={isFolder ? texts.upload.chooseFolder : texts.upload.chooseFiles}
            onChange={({ target }) => {
                take(target.files === null ? [] : fromField(target.files));
                // so that the same choice counts again
                target.value = '';
            }}
        />
    );
    return (
        <>
            <div
                className={mergeClasses(styles.zone, isOver && styles.over)}
                onDragOver={(event) => {
                    event.preventDefault();
                    setIsOver(true);
                }}
                onDragLeave={() => setIsOver(false)}
                onDrop={drop}
            >
                <Text>{texts.upload.drop}</Text>
                <div className={styles.buttons}>
                    <Button icon={<DocumentRegular />} disabled={isDisabled} onClick={() => files.current?.click()}>
                        {texts.upload.chooseFiles}
                    </Button>
                    <Button icon={<FolderRegular />} disabled={isDisabled} onClick={() => folder.current?.click()}>
                        {texts.upload.chooseFolder}
                    </Button>
                </div>
                {field(files, false)}
                {field(folder, true)}
            </div>
            <ErrorMessage error={problem} />
            {selection !== undefined && (
                <div className={styles.chosen}>
                    <KindPicture kind={kindOf({ start_path: startOf(selection) })} />
                    <span className={styles.name}>
                        <TwoLines first={<strong>{nameOf(selection)}</strong>} second={amountOf(selection)} />
                    </span>
                    <Button
                        appearance="subtle"
                        icon={<DismissRegular />}
                        aria-label={texts.upload.clear}
                        disabled={isDisabled}
                        onClick={() => onSelect(undefined)}
                    />
                </div>
            )}
        </>
    );

    function nameOf({ name, isFolder, files }: Selection): string {
        if (isFolder) {
            return texts.upload.folder(name);
        }
        return name === '' ? texts.common.files(files.length) : name;
    }

    function amountOf(chosen: Selection): string {
        const bytes = formats.bytes(totalBytes(chosen));
        return chosen.files.length === 1 ? bytes : `${texts.common.files(chosen.files.length)} · ${bytes}`;
    }
}
