import { Button, MessageBar, MessageBarBody, makeStyles, tokens } from '@fluentui/react-components';
import { useInfiniteQuery } from '@tanstack/react-query';
import type { Artifact } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { Link } from 'react-router';
import { capitalised } from '../language/formats.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { artifactsQuery } from '../queries.ts';
import { usePerson } from '../signin/SignInContext.ts';
import { type Column, DataTable } from '../ui/DataTable.tsx';
import { EmptyNote } from '../ui/EmptyNote.tsx';
import { Loaded } from '../ui/Loaded.tsx';
import { Page } from '../ui/Page.tsx';
import { SearchField } from '../ui/SearchField.tsx';
import { TwoLines } from '../ui/TwoLines.tsx';
import { othersWithAccess, sharedBy } from './access.ts';
import { EndCell } from './EndCell.tsx';
import { KindPicture } from './KindPicture.tsx';
import { kindOf } from './kind.ts';

const useStyles = makeStyles({
    title: { display: 'flex', alignItems: 'center', gap: '14px' },
    link: {
        fontSize: tokens.fontSizeBase300,
        fontWeight: tokens.fontWeightSemibold,
        color: tokens.colorNeutralForeground1,
        textDecorationLine: 'none',
        overflowWrap: 'anywhere',
        ':hover': { textDecorationLine: 'underline' },
        ':focus-visible': { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: '2px' },
    },
    more: { alignSelf: 'center' },
});

function TitleCell({ artifact }: { artifact: Artifact }) {
    const styles = useStyles();
    const { texts, formats } = useWords();
    const { current } = artifact;
    const kind = current ? kindOf(current) : 'folder';
    const amount = current && (current.files === 1 ? formats.bytes(current.bytes) : texts.common.files(current.files));
    return (
        <span className={styles.title}>
            <KindPicture kind={kind} />
            <TwoLines
                first={
                    <Link to={`/a/${artifact.id}`} className={styles.link}>
                        {artifact.title}
                    </Link>
                }
                second={current ? `${texts.kinds[kind]} · ${amount}` : texts.lists.nothingUploaded}
            />
        </span>
    );
}

function useColumns(view: 'mine' | 'shared'): Column<Artifact>[] {
    const { texts, formats } = useWords();
    const { me } = usePerson();
    const { lists } = texts;
    const title = { label: lists.title, cell: (artifact: Artifact) => <TitleCell artifact={artifact} /> };
    const access = (artifact: Artifact) => {
        // who may only read is not told who else can
        if (artifact.right === 'read') {
            return lists.youAndOthers;
        }
        const { people, crews } = othersWithAccess(artifact, me.id, texts);
        const names = people.length === 0 ? lists.onlyYou : people.join(', ');
        return <TwoLines first={names} second={crews === 0 ? lists.noCrew : lists.crews(crews)} />;
    };
    const changed = ({ current, changed_at, creator }: Artifact) => {
        const by = current?.by ?? creator;
        const who = lists.filesBy(by.id === me.id ? texts.common.byYou : by.name);
        return <TwoLines first={capitalised(formats.moment(changed_at))} second={who} />;
    };
    const end = (artifact: Artifact) => <EndCell time={artifact.expires_at} />;
    if (view === 'mine') {
        return [
            { ...title, width: 38 },
            { label: lists.access, width: 24, cell: access },
            { label: lists.changed, width: 21, cell: changed },
            { label: lists.expires, width: 17, cell: end },
        ];
    }
    return [
        { ...title, width: 36 },
        { label: lists.from, width: 18, cell: (artifact) => sharedBy(artifact, me.id, texts) },
        { label: lists.yourRight, width: 12, cell: ({ right }) => texts.rights[right] },
        { label: lists.changed, width: 18, cell: changed },
        { label: lists.expires, width: 16, cell: end },
    ];
}

export function ArtifactsPage({ view }: { view: 'mine' | 'shared' }) {
    const styles = useStyles();
    const { texts } = useWords();
    const [text, setText] = useState('');
    const query = useInfiniteQuery(artifactsQuery(view, text));
    const columns = useColumns(view);
    const { lists } = texts;
    const title = lists[view];
    const nothing = view === 'mine' ? lists.noneMine : lists.noneShared;
    return (
        <Page title={title} actions={<SearchField label={lists.search} onSearch={setText} />}>
            <Loaded query={query}>
                {({ pages }) => {
                    const items = pages.flatMap(({ data }) => data);
                    return (
                        <>
                            {pages.some(({ is_incomplete }) => is_incomplete) && (
                                <MessageBar intent="warning" layout="multiline">
                                    <MessageBarBody>{lists.incomplete}</MessageBarBody>
                                </MessageBar>
                            )}
                            {items.length === 0 ? (
                                <EmptyNote>{text === '' ? nothing : lists.noneFound}</EmptyNote>
                            ) : (
                                <DataTable label={title} columns={columns} items={items} />
                            )}
                        </>
                    );
                }}
            </Loaded>
            {query.hasNextPage && (
                <Button
                    className={styles.more}
                    disabled={query.isFetchingNextPage}
                    onClick={() => query.fetchNextPage()}
                >
                    {lists.more}
                </Button>
            )}
        </Page>
    );
}
