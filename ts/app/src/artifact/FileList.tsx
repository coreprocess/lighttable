import { makeStyles, mergeClasses, tokens } from '@fluentui/react-components';
import {
    DocumentPdfRegular,
    DocumentRegular,
    DocumentTextRegular,
    ImageRegular,
    TableRegular,
} from '@fluentui/react-icons';
import type { ArtifactFile } from '@this/lighttable-api/types.ts';
import type { ReactElement } from 'react';
import { type Kind, kindOfFile } from '../artifacts/kind.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { NARROW } from '../ui/DataTable.tsx';
import { TwoLines } from '../ui/TwoLines.tsx';

const useStyles = makeStyles({
    list: { margin: 0, padding: 0, listStyleType: 'none' },
    frame: {
        flex: '0 0 240px',
        boxSizing: 'border-box',
        padding: '16px 12px',
        overflowY: 'auto',
        backgroundColor: tokens.colorNeutralBackground1,
        borderRight: `1px solid ${tokens.colorNeutralStroke2}`,
        [NARROW]: {
            flexBasis: 'auto',
            maxHeight: '35%',
            padding: '8px 12px',
            borderRightStyle: 'none',
            borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
        },
    },
    file: {
        display: 'flex',
        alignItems: 'center',
        gap: '12px',
        width: '100%',
        padding: '8px 12px',
        border: 'none',
        borderRadius: tokens.borderRadiusMedium,
        backgroundColor: 'transparent',
        color: tokens.colorNeutralForeground1,
        fontFamily: 'inherit',
        fontSize: 'inherit',
        textAlign: 'left',
        overflowWrap: 'anywhere',
        cursor: 'pointer',
        ':hover': { backgroundColor: tokens.colorNeutralBackground1Hover },
        ':focus-visible': { outline: `2px solid ${tokens.colorStrokeFocus2}` },
    },
    chosen: {
        backgroundColor: tokens.colorBrandBackground2,
        ':hover': { backgroundColor: tokens.colorBrandBackground2 },
    },
    icon: { flexShrink: 0, fontSize: '20px' },
});

const ICONS: Record<Kind, ReactElement> = {
    report: <DocumentTextRegular />,
    pdf: <DocumentPdfRegular />,
    image: <ImageRegular />,
    sheet: <TableRegular />,
    file: <DocumentRegular />,
    folder: <DocumentRegular />,
};

type Props = { files: ArtifactFile[]; chosen?: string; onChoose: (path: string) => void };

/** The files of an artifact that has no page to begin with. */
export function FileList({ files, chosen, onChoose }: Props) {
    const styles = useStyles();
    const { texts, formats } = useWords();
    return (
        <nav className={styles.frame} aria-label={texts.artifact.fileList}>
            <ul className={styles.list}>
                {files.map(({ path, size }) => (
                    <li key={path}>
                        <button
                            type="button"
                            className={mergeClasses(styles.file, path === chosen && styles.chosen)}
                            aria-current={path === chosen}
                            onClick={() => onChoose(path)}
                        >
                            <span aria-hidden="true" className={styles.icon}>
                                {ICONS[kindOfFile(path)]}
                            </span>
                            <TwoLines first={<strong>{path}</strong>} second={formats.bytes(size)} />
                        </button>
                    </li>
                ))}
            </ul>
        </nav>
    );
}
