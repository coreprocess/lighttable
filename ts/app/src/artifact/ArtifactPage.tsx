import { Button, MessageBar, MessageBarActions, MessageBarBody, makeStyles, tokens } from '@fluentui/react-components';
import { useQuery } from '@tanstack/react-query';
import { ApiError } from '@this/lighttable-api/error.ts';
import type { ArtifactDetails, Sight } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { useParams, useSearchParams } from 'react-router';
import { useWords } from '../language/LanguageContext.tsx';
import { artifactQuery, sightQuery } from '../queries.ts';
import { NotFoundPage } from '../shell/NotFoundPage.tsx';
import { Shell } from '../shell/Shell.tsx';
import { NARROW } from '../ui/DataTable.tsx';
import { EmptyNote } from '../ui/EmptyNote.tsx';
import { Loaded } from '../ui/Loaded.tsx';
import { ReplaceDialog } from '../upload/ReplaceDialog.tsx';
import { ArtifactHeader, type Dialog, PHONE_BAR } from './ArtifactHeader.tsx';
import { DeleteDialog, ExtendDialog, RenameDialog } from './dialogs.tsx';
import { Ended } from './Ended.tsx';
import { FileList } from './FileList.tsx';
import { FileView } from './FileView.tsx';
import { NoAccess } from './NoAccess.tsx';
import { SharePanel } from './SharePanel.tsx';
import { VersionsPanel } from './VersionsPanel.tsx';

const useStyles = makeStyles({
    page: {
        display: 'flex',
        flexDirection: 'column',
        height: '100dvh',
        backgroundColor: tokens.colorNeutralBackground3,
        // what the actions cover on a phone
        [NARROW]: { boxSizing: 'border-box', paddingBottom: PHONE_BAR },
    },
    body: { position: 'relative', display: 'flex', flex: '1 1 0', minHeight: 0, [NARROW]: { flexDirection: 'column' } },
    content: { flex: '1 1 0', minWidth: 0, minHeight: 0 },
    note: { padding: '32px' },
});

/** What the address says beside the artifact, so that "back" and a copied address work. */
function useChoices() {
    const [params, setParams] = useSearchParams();
    const change = (name: string, value: string | undefined) =>
        setParams((before) => {
            const after = new URLSearchParams(before);
            if (value === undefined) {
                after.delete(name);
            } else {
                after.set(name, value);
            }
            return after;
        });
    const version = Number(params.get('version'));
    return {
        panel: params.get('panel') ?? undefined,
        file: params.get('file') ?? undefined,
        version: Number.isInteger(version) && version > 0 ? version : undefined,
        change,
    };
}

export function ArtifactPage() {
    const { id = '' } = useParams();
    const query = useQuery(artifactQuery(id));
    const { error } = query;
    if (error instanceof ApiError) {
        switch (error.kind) {
            case 'permission_error':
                return (
                    <Shell>
                        <NoAccess id={id} />
                    </Shell>
                );
            case 'expired_error':
            case 'deleted_error':
                return (
                    <Shell>
                        <Ended isExpired={error.kind === 'expired_error'} at={error.endedAt} />
                    </Shell>
                );
            case 'not_found_error':
                return (
                    <Shell>
                        <NotFoundPage />
                    </Shell>
                );
        }
    }
    return <Loaded query={query}>{(artifact) => <Opened key={id} artifact={artifact} />}</Loaded>;
}

function Opened({ artifact }: { artifact: ArtifactDetails }) {
    const styles = useStyles();
    const { texts, formats } = useWords();
    const { panel, file, version, change } = useChoices();
    const [dialog, setDialog] = useState<Dialog>();
    const { id, title, current, right } = artifact;
    const shown = version ?? current?.number;
    const query = useQuery({ ...sightQuery(id, shown ?? 0), enabled: shown !== undefined });
    const isOld = version !== undefined && version !== current?.number;
    const canEdit = right === 'edit';
    const closePanel = () => change('panel', undefined);
    const closeDialog = () => setDialog(undefined);
    return (
        <div className={styles.page}>
            <title>{`${title} – Lighttable`}</title>
            <ArtifactHeader
                artifact={artifact}
                sight={query.data}
                onPanel={(name) => change('panel', name === panel ? undefined : name)}
                onDialog={setDialog}
            />
            {isOld && query.data && (
                <MessageBar intent="warning" role="status">
                    <MessageBarBody>
                        {texts.artifact.oldVersion(version, formats.moment(query.data.version.created_at))}
                    </MessageBarBody>
                    <MessageBarActions>
                        <Button onClick={() => change('version', undefined)}>{texts.artifact.toCurrent}</Button>
                    </MessageBarActions>
                </MessageBar>
            )}
            <div className={styles.body}>
                {shown === undefined ? (
                    <main className={styles.content}>
                        <div className={styles.note}>
                            <EmptyNote>{texts.artifact.empty}</EmptyNote>
                        </div>
                    </main>
                ) : (
                    <Loaded query={query}>
                        {(sight) => (
                            <Content
                                title={title}
                                sight={sight}
                                chosen={file}
                                hasList={panel === 'files'}
                                onChoose={(path) => change('file', path)}
                            />
                        )}
                    </Loaded>
                )}
                {canEdit && panel === 'share' && <SharePanel artifact={artifact} onClose={closePanel} />}
                {canEdit && panel === 'versions' && (
                    <VersionsPanel
                        artifact={artifact}
                        shown={version}
                        onShow={(number) => change('version', number === undefined ? undefined : `${number}`)}
                        onClose={closePanel}
                    />
                )}
            </div>
            {dialog === 'replace' && (
                <ReplaceDialog artifact={artifact} onDone={() => change('version', undefined)} onClose={closeDialog} />
            )}
            {dialog === 'rename' && <RenameDialog artifact={artifact} onClose={closeDialog} />}
            {dialog === 'extend' && <ExtendDialog artifact={artifact} onClose={closeDialog} />}
            {dialog === 'delete' && <DeleteDialog artifact={artifact} onClose={closeDialog} />}
        </div>
    );
}

type ContentProps = {
    title: string;
    sight: Sight;
    chosen?: string;
    /** Whether the files are listed also beside a page the artifact begins with. */
    hasList: boolean;
    onChoose: (path: string) => void;
};

function Content({ title, sight, chosen, hasList, onChoose }: ContentProps) {
    const styles = useStyles();
    const { files, version } = sight;
    const start = version.start_path ?? undefined;
    const find = (wanted?: string) => files.find(({ path }) => path === wanted);
    const isListed = start === undefined || hasList;
    const file = (isListed ? find(chosen) : undefined) ?? find(start) ?? files[0];
    return (
        <>
            {isListed && <FileList files={files} chosen={file?.path} onChoose={onChoose} />}
            <main className={styles.content}>
                {file !== undefined && <FileView title={title} sight={sight} file={file} />}
            </main>
        </>
    );
}
