import { Button, Checkbox, makeStyles, Text, tokens } from '@fluentui/react-components';
import { useInfiniteQuery } from '@tanstack/react-query';
import type { Overview } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { EndCell } from '../artifacts/EndCell.tsx';
import { useWords } from '../language/LanguageContext.tsx';
import { overviewQuery } from '../queries.ts';
import { usePerson } from '../signin/SignInContext.ts';
import { type Column, DataTable } from '../ui/DataTable.tsx';
import { EmptyNote } from '../ui/EmptyNote.tsx';
import { Loaded } from '../ui/Loaded.tsx';
import { SearchField } from '../ui/SearchField.tsx';
import { TwoLines } from '../ui/TwoLines.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';
import { AdminPage } from './AdminPage.tsx';
import { DeleteAnyDialog } from './DeleteAnyDialog.tsx';
import { TransferDialog } from './TransferDialog.tsx';

const useStyles = makeStyles({
    warning: { fontWeight: tokens.fontWeightSemibold, color: tokens.colorPaletteDarkOrangeForeground1 },
    delete: { color: tokens.colorStatusDangerForeground1 },
    more: { alignSelf: 'center' },
});

type Action = { name: 'transfer' | 'delete'; artifact: Overview };

export function OverviewPage() {
    const styles = useStyles();
    const layout = useLayoutStyles();
    const { texts, formats } = useWords();
    const { me } = usePerson();
    const { admin, lists } = texts;
    const [text, setText] = useState('');
    const [withoutPerson, setWithoutPerson] = useState(false);
    const [action, setAction] = useState<Action>();
    const query = useInfiniteQuery({ ...overviewQuery(text, withoutPerson), enabled: me.is_admin });

    const editors = ({ editors, is_open_to_people, others }: Overview) => {
        const names = formats.names(editors.map(({ name }) => name));
        const warning = <span className={styles.warning}>{admin.nobody}</span>;
        const first = !is_open_to_people ? admin.private : editors.length === 0 ? warning : names;
        return others > 0 ? <TwoLines first={first} second={admin.others(others)} /> : first;
    };
    const actions = (artifact: Overview) => (
        <span className={layout.rowCentered}>
            <Button size="small" onClick={() => setAction({ name: 'transfer', artifact })}>
                {admin.transfer}
            </Button>
            <Button
                size="small"
                appearance="subtle"
                className={styles.delete}
                onClick={() => setAction({ name: 'delete', artifact })}
            >
                {texts.common.delete}
            </Button>
        </span>
    );
    const columns: Column<Overview>[] = [
        {
            label: lists.title,
            width: 30,
            cell: ({ title, creator_name }) => (
                <TwoLines first={<strong>{title}</strong>} second={admin.createdBy(creator_name)} />
            ),
        },
        { label: admin.editors, width: 22, cell: editors },
        { label: admin.size, width: 11, cell: ({ bytes }) => formats.bytes(bytes) },
        { label: lists.expires, width: 17, cell: ({ expires_at }) => <EndCell time={expires_at} /> },
        { label: admin.actions, width: 20, cell: actions, isPlain: true },
    ];
    const nothing = text !== '' ? lists.noneFound : withoutPerson ? admin.noneWithoutPerson : admin.none;
    const filters = (
        <div className={layout.rowCentered}>
            <Checkbox
                label={admin.withoutPerson}
                checked={withoutPerson}
                onChange={(_, { checked }) => setWithoutPerson(checked === true)}
            />
            <SearchField label={lists.search} onSearch={setText} />
        </div>
    );
    const close = () => setAction(undefined);
    return (
        <AdminPage title={admin.all} actions={filters}>
            <Loaded query={query}>
                {({ pages }) => {
                    const items = pages.flatMap(({ data }) => data);
                    return items.length === 0 ? (
                        <EmptyNote>{nothing}</EmptyNote>
                    ) : (
                        <DataTable label={admin.all} columns={columns} items={items} />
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
            <Text className={layout.quiet}>{admin.hint}</Text>
            {action?.name === 'transfer' && <TransferDialog artifact={action.artifact} onClose={close} />}
            {action?.name === 'delete' && <DeleteAnyDialog artifact={action.artifact} onClose={close} />}
        </AdminPage>
    );
}
