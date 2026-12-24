import { Field, Input, Select, Text } from '@fluentui/react-components';
import { useQuery } from '@tanstack/react-query';
import { answer } from '@this/lighttable-api/client.ts';
import { useState } from 'react';
import { api } from '../api.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { termsQuery } from '../queries.ts';
import { Hint } from '../ui/ErrorMessage.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';
import { type Selection, titleOf } from './chosenFiles.ts';
import { FilePicker } from './FilePicker.tsx';
import { Sending, useSending } from './Sending.tsx';
import { upload } from './send.ts';
import { TermOptions } from './TermOptions.tsx';

type Props = { onDone: (id: string) => void; onClose: () => void };

export function NewArtifactDialog({ onDone, onClose }: Props) {
    const layout = useLayoutStyles();
    const { texts } = useWords();
    const terms = useQuery(termsQuery);
    const [selection, setSelection] = useState<Selection>();
    // until the person writes one, the files give it
    const [ownTitle, setOwnTitle] = useState<string>();
    const [hours, setHours] = useState('');
    const { sent, run } = useSending();
    const [attempt] = useState(() => crypto.randomUUID());

    const title = ownTitle ?? (selection === undefined ? '' : titleOf(selection));
    const submit = () => {
        if (selection === undefined) {
            throw new Hint(texts.upload.chooseFirst);
        }
        if (title.trim() === '') {
            throw new Hint(texts.upload.titleFirst);
        }
        return run(async (signal, onProgress) => {
            // a second try fills the artifact that the first one created, unless something about it was changed
            const key = [attempt, hours, title].join(' ');
            const body = { title, keep_hours: hours === '' ? undefined : Number(hours), key };
            const { id, current } = await answer(api.POST('/v1/artifacts', { body, signal }));
            // the first try may have got through without its answer
            await upload({ id, basedOn: current?.number, selection, signal, onProgress });
            return id;
        });
    };
    return (
        <FormDialog
            title={texts.upload.title}
            submitLabel={texts.upload.submit}
            submit={async () => submit()}
            onDone={onDone}
            onClose={onClose}
        >
            <FilePicker selection={selection} isDisabled={sent !== undefined} onSelect={setSelection} />
            <Field label={texts.upload.titleField}>
                <Input value={title} onChange={(_, { value }) => setOwnTitle(value)} />
            </Field>
            <Field label={texts.upload.keep}>
                <Select value={hours} onChange={(_, { value }) => setHours(value)}>
                    <TermOptions longestDays={terms.data?.shared_days} />
                </Select>
            </Field>
            <Text className={layout.quiet}>{texts.upload.hint}</Text>
            <Sending sent={sent} selection={selection} />
        </FormDialog>
    );
}
