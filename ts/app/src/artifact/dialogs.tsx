// The small dialogs behind "More".

import { Field, Input, Select, Text } from '@fluentui/react-components';
import { DeleteRegular } from '@fluentui/react-icons';
import { useQuery } from '@tanstack/react-query';
import { answer } from '@this/lighttable-api/client.ts';
import type { ArtifactDetails } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { useNavigate } from 'react-router';
import { api } from '../api.ts';
import { othersWithAccess } from '../artifacts/access.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { termsQuery } from '../queries.ts';
import { usePerson } from '../signin/SignInContext.ts';
import { Hint } from '../ui/ErrorMessage.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { useNotify } from '../ui/notify.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';
import { TermOptions } from '../upload/TermOptions.tsx';

const HOUR_MS = 60 * 60 * 1000;
const DAY_HOURS = 24;

type Props = { artifact: ArtifactDetails; onClose: () => void };

export function RenameDialog({ artifact, onClose }: Props) {
    const { texts } = useWords();
    const [title, setTitle] = useState(artifact.title);
    const submit = async () => {
        if (title.trim() === '') {
            throw new Hint(texts.upload.titleFirst);
        }
        const params = { path: { id: artifact.id } };
        await answer(api.PATCH('/v1/artifacts/{id}', { params, body: { title } }));
    };
    return (
        <FormDialog title={texts.artifact.rename} submitLabel={texts.common.save} submit={submit} onClose={onClose}>
            <Field label={texts.upload.titleField}>
                <Input value={title} onChange={(_, { value }) => setTitle(value)} />
            </Field>
        </FormDialog>
    );
}

export function ExtendDialog({ artifact, onClose }: Props) {
    const layout = useLayoutStyles();
    const { texts, formats } = useWords();
    const { extend } = texts;
    const notify = useNotify();
    const longestDays = useQuery(termsQuery).data?.shared_days;
    const [hours, setHours] = useState('');
    const params = { path: { id: artifact.id } };
    const submit = () => {
        const body = { hours: hours === '' ? undefined : Number(hours) };
        return answer(api.POST('/v1/artifacts/{id}/extend', { params, body }));
    };
    const chosenHours = hours === '' ? (longestDays ?? 0) * DAY_HOURS : Number(hours);
    const end = new Date(Date.now() + chosenHours * HOUR_MS).toISOString();
    return (
        <FormDialog
            title={extend.title}
            submitLabel={extend.title}
            submit={submit}
            onDone={() => notify(extend.done)}
            onClose={onClose}
        >
            <Text className={layout.quiet}>{extend.now(artifact.title, formats.day(artifact.expires_at))}</Text>
            <Field label={texts.upload.keep}>
                <Select value={hours} onChange={(_, { value }) => setHours(value)}>
                    <TermOptions longestDays={longestDays} />
                </Select>
            </Field>
            {longestDays !== undefined && (
                <>
                    <Text>
                        {extend.newEnd} <strong>{formats.day(end)}</strong>
                    </Text>
                    <Text className={layout.quiet}>{extend.hint(texts.common.days(longestDays))}</Text>
                </>
            )}
        </FormDialog>
    );
}

export function DeleteDialog({ artifact, onClose }: Props) {
    const { texts, formats } = useWords();
    const { me } = usePerson();
    const notify = useNotify();
    const navigate = useNavigate();
    const { people, crews } = othersWithAccess(artifact, me.id, texts);
    const losing = crews === 0 ? people : [...people, texts.lists.crews(crews)];
    const submit = async () => {
        await answer(api.DELETE('/v1/artifacts/{id}', { params: { path: { id: artifact.id } } }));
        // before the page is told that its artifact is gone
        await navigate('/');
    };
    return (
        <FormDialog
            title={texts.delete.question(artifact.title)}
            submitLabel={texts.delete.submit}
            submitIcon={<DeleteRegular />}
            isDanger
            submit={submit}
            onDone={() => notify(texts.delete.done)}
            onClose={onClose}
        >
            <Text>{texts.delete.text}</Text>
            {losing.length > 0 && <Text>{texts.delete.lose(formats.names(losing))}</Text>}
        </FormDialog>
    );
}
