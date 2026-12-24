import {
    Button,
    Menu,
    MenuItem,
    MenuList,
    MenuPopover,
    MenuTrigger,
    makeStyles,
    Subtitle2,
    tokens,
} from '@fluentui/react-components';
import {
    ArrowDownloadRegular,
    ArrowUploadRegular,
    CalendarAddRegular,
    ChevronLeftRegular,
    DeleteRegular,
    FolderOpenRegular,
    HistoryRegular,
    LinkRegular,
    MoreHorizontalRegular,
    PersonAddRegular,
    RenameRegular,
} from '@fluentui/react-icons';
import { useQuery } from '@tanstack/react-query';
import type { ArtifactDetails, Sight } from '@this/lighttable-api/types.ts';
import { useNavigate } from 'react-router';
import { useWords } from '../language/LanguageContext.tsx';
import { contactsQuery } from '../queries.ts';
import { usePerson } from '../signin/SignInContext.ts';
import { CopyButton } from '../ui/CopyButton.tsx';
import { NARROW } from '../ui/DataTable.tsx';
import { downloadAddress } from './viewer.ts';

/** The height of the actions where they are at the lower edge. */
export const PHONE_BAR = '49px';

const useStyles = makeStyles({
    header: {
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        gap: '8px 16px',
        padding: '10px 24px 10px 16px',
        backgroundColor: tokens.colorNeutralBackground1,
        borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
        [NARROW]: { padding: '8px' },
    },
    about: { flex: '1 1 0', minWidth: 0 },
    title: { margin: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' },
    detail: { color: tokens.colorNeutralForeground2 },
    actions: {
        display: 'flex',
        gap: '8px',
        // on a phone, at the lower edge of the screen
        [NARROW]: {
            position: 'fixed',
            zIndex: 2,
            insetInline: 0,
            bottom: 0,
            boxSizing: 'border-box',
            height: PHONE_BAR,
            padding: '8px 12px',
            justifyContent: 'space-between',
            backgroundColor: tokens.colorNeutralBackground1,
            borderTop: `1px solid ${tokens.colorNeutralStroke2}`,
            // the words need the room
            '& .fui-Button:not([aria-haspopup]) > .fui-Button__icon': { display: 'none' },
        },
    },
});

export type Dialog = 'replace' | 'rename' | 'extend' | 'delete';

type Props = {
    artifact: ArtifactDetails;
    sight?: Sight;
    onPanel: (panel: 'share' | 'versions' | 'files') => void;
    onDialog: (dialog: Dialog) => void;
};

export function ArtifactHeader({ artifact, sight, onPanel, onDialog }: Props) {
    const styles = useStyles();
    const { texts } = useWords();
    const navigate = useNavigate();
    const { title, is_own, right, address } = artifact;
    // behind the page the artifact begins with
    const hasHiddenFiles = sight !== undefined && !!sight.version.start_path && sight.files.length > 1;
    return (
        <header className={styles.header}>
            <Button
                appearance="subtle"
                icon={<ChevronLeftRegular />}
                aria-label={texts.common.toOverview}
                onClick={() => navigate(is_own ? '/' : '/shared')}
            />
            <div className={styles.about}>
                <Subtitle2 as="h1" block className={styles.title} title={title}>
                    {title}
                </Subtitle2>
                <Description artifact={artifact} />
            </div>
            <div className={styles.actions}>
                {right === 'edit' ? (
                    <>
                        <Button appearance="primary" icon={<PersonAddRegular />} onClick={() => onPanel('share')}>
                            {texts.share.title}
                        </Button>
                        <Button icon={<HistoryRegular />} onClick={() => onPanel('versions')}>
                            {texts.versions.title}
                        </Button>
                    </>
                ) : (
                    <CopyButton text={address} label={texts.artifact.copyAddress} icon={<LinkRegular />} />
                )}
                {sight !== undefined && <Download sight={sight} />}
                {(right === 'edit' || hasHiddenFiles) && (
                    <More
                        canEdit={right === 'edit'}
                        onFiles={hasHiddenFiles ? () => onPanel('files') : undefined}
                        onDialog={onDialog}
                    />
                )}
            </div>
        </header>
    );
}

function Description({ artifact }: { artifact: ArtifactDetails }) {
    const styles = useStyles();
    const { texts, formats } = useWords();
    const { me } = usePerson();
    const { id, current, right, expires_at } = artifact;
    const isReader = right === 'read';
    const { data: editors = [] } = useQuery({ ...contactsQuery(id), enabled: isReader });
    const { asOf, asOfBy, expiresOn, readOnly } = texts.artifact;
    const parts = [expiresOn(formats.day(expires_at))];
    if (current) {
        const time = formats.moment(current.created_at);
        const by = current.by.id === me.id ? texts.common.byYou : current.by.name;
        parts.unshift(isReader ? asOf(time) : asOfBy(time, by));
        if (!current.start_path) {
            parts.unshift(texts.common.files(current.files));
        }
    }
    if (isReader) {
        parts.push(readOnly(formats.names(editors.map(({ name }) => name))));
    }
    return <div className={styles.detail}>{parts.join(' · ')}</div>;
}

function Download({ sight }: { sight: Sight }) {
    const { texts } = useWords();
    const [only, second] = sight.files;
    const isOne = only !== undefined && second === undefined;
    const address = isOne ? downloadAddress(sight.base, only.path) : `${sight.base}all.zip`;
    const label = isOne || sight.version.start_path ? texts.artifact.download : texts.artifact.downloadAll;
    return (
        <Button as="a" href={address} icon={<ArrowDownloadRegular />}>
            {label}
        </Button>
    );
}

type MoreProps = { canEdit: boolean; onFiles?: () => void; onDialog: (dialog: Dialog) => void };

function More({ canEdit, onFiles, onDialog }: MoreProps) {
    const { texts } = useWords();
    return (
        <Menu>
            <MenuTrigger disableButtonEnhancement>
                <Button appearance="subtle" icon={<MoreHorizontalRegular />} aria-label={texts.artifact.more} />
            </MenuTrigger>
            <MenuPopover>
                <MenuList>
                    {onFiles && (
                        <MenuItem icon={<FolderOpenRegular />} onClick={onFiles}>
                            {texts.artifact.allFiles}
                        </MenuItem>
                    )}
                    {canEdit && (
                        <>
                            <MenuItem icon={<ArrowUploadRegular />} onClick={() => onDialog('replace')}>
                                {texts.upload.replaceTitle}
                            </MenuItem>
                            <MenuItem icon={<RenameRegular />} onClick={() => onDialog('rename')}>
                                {texts.artifact.rename}
                            </MenuItem>
                            <MenuItem icon={<CalendarAddRegular />} onClick={() => onDialog('extend')}>
                                {texts.extend.title}
                            </MenuItem>
                            <MenuItem icon={<DeleteRegular />} onClick={() => onDialog('delete')}>
                                {texts.common.delete}
                            </MenuItem>
                        </>
                    )}
                </MenuList>
            </MenuPopover>
        </Menu>
    );
}
