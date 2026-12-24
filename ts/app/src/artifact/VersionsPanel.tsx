import { Badge, Button, makeStyles, Text, tokens } from '@fluentui/react-components';
import { useMutation, useQuery } from '@tanstack/react-query';
import { answer } from '@this/lighttable-api/client.ts';
import type { ArtifactDetails, Version } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { api } from '../api.ts';
import { capitalised } from '../language/formats.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { termsQuery, versionsQuery } from '../queries.ts';
import { ErrorMessage } from '../ui/ErrorMessage.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { Loaded } from '../ui/Loaded.tsx';
import { useNotify } from '../ui/notify.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';
import { SidePanel } from './SidePanel.tsx';

const useStyles = makeStyles({
    list: { margin: 0, padding: 0, listStyleType: 'none' },
    version: { padding: '14px 0', borderBottom: `1px solid ${tokens.colorNeutralStroke2}` },
    head: { display: 'flex', alignItems: 'center', justifyContent: 'space-between' },
    actions: { display: 'flex', flexWrap: 'wrap', gap: '4px', margin: '6px 0 0 -8px' },
    delete: { color: tokens.colorStatusDangerForeground1 },
});

type Props = {
    artifact: ArtifactDetails;
    /** The old version that is shown right now. */
    shown?: number;
    onShow: (number: number | undefined) => void;
    onClose: () => void;
};

export function VersionsPanel({ artifact, shown, onShow, onClose }: Props) {
    const styles = useStyles();
    const layout = useLayoutStyles();
    const { texts, formats } = useWords();
    const { versions } = texts;
    const notify = useNotify();
    const { id } = artifact;
    const query = useQuery(versionsQuery(id));
    const terms = useQuery(termsQuery);
    const [deleting, setDeleting] = useState<number>();
    const restore = useMutation({
        mutationFn: (number: number) =>
            answer(
                api.POST('/v1/artifacts/{id}/versions/{number}/restore', {
                    params: { path: { id, number } },
                    body: { based_on: artifact.current?.number ?? 0 },
                })
            ),
        onSuccess: () => {
            onShow(undefined);
            notify(versions.restored);
        },
    });
    const remove = async (number: number) => {
        await answer(api.DELETE('/v1/artifacts/{id}/versions/{number}', { params: { path: { id, number } } }));
        if (number === shown) {
            onShow(undefined);
        }
    };
    const actions = (number: number) => (
        <div className={styles.actions}>
            <Button size="small" appearance="subtle" onClick={() => onShow(number)}>
                {versions.view}
            </Button>
            <Button
                size="small"
                appearance="subtle"
                disabled={restore.isPending}
                onClick={() => restore.mutate(number)}
            >
                {versions.restore}
            </Button>
            <Button size="small" appearance="subtle" className={styles.delete} onClick={() => setDeleting(number)}>
                {texts.common.delete}
            </Button>
        </div>
    );
    const row = ({ number, created_at, by, deleted_at }: Version) => (
        <li key={number} className={styles.version} aria-current={number === shown}>
            <div className={styles.head}>
                <strong>{versions.version(number)}</strong>
                {number === artifact.current?.number && <Badge appearance="tint">{versions.current}</Badge>}
            </div>
            <div className={layout.quiet}>{`${capitalised(formats.moment(created_at))} · ${by.name}`}</div>
            {deleted_at && <div className={layout.quiet}>{versions.deletedOn(formats.day(deleted_at))}</div>}
            {number !== artifact.current?.number && actions(number)}
        </li>
    );
    return (
        <SidePanel title={versions.title} onClose={onClose}>
            {terms.data && (
                <Text className={layout.quiet}>{versions.hint(texts.common.days(terms.data.version_days))}</Text>
            )}
            <ErrorMessage error={restore.error} />
            <Loaded query={query}>{(all) => <ul className={styles.list}>{all.map(row)}</ul>}</Loaded>
            {deleting !== undefined && (
                <FormDialog
                    title={versions.deleteQuestion(deleting)}
                    submitLabel={texts.delete.submit}
                    isDanger
                    submit={() => remove(deleting)}
                    onClose={() => setDeleting(undefined)}
                >
                    <Text>{versions.deleteText}</Text>
                </FormDialog>
            )}
        </SidePanel>
    );
}
