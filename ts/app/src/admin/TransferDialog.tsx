import { Field, Input, Text } from '@fluentui/react-components';
import { answer } from '@this/lighttable-api/client.ts';
import type { Overview } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { api } from '../api.ts';
import { type Chosen, DirectoryField } from '../directory/DirectoryField.tsx';
import { useWords } from '../language/LanguageContext.tsx';
import { Hint } from '../ui/ErrorMessage.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { useNotify } from '../ui/notify.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';

export function TransferDialog({ artifact, onClose }: { artifact: Overview; onClose: () => void }) {
    const layout = useLayoutStyles();
    const { texts } = useWords();
    const { admin } = texts;
    const notify = useNotify();
    const [person, setPerson] = useState<Chosen>();
    const [reason, setReason] = useState('');
    const submit = async () => {
        if (person === undefined) {
            throw new Hint(admin.personFirst);
        }
        if (reason.trim() === '') {
            throw new Hint(admin.reasonFirst);
        }
        const params = { path: { id: artifact.id } };
        const body = { person_id: person.id, reason };
        await answer(api.PUT('/v1/admin/artifacts/{id}/editor', { params, body }));
    };
    return (
        <FormDialog
            title={admin.transferTitle}
            submitLabel={admin.transfer}
            submit={submit}
            onDone={() => notify(admin.transferred)}
            onClose={onClose}
        >
            <Text className={layout.quiet}>{artifact.title}</Text>
            <DirectoryField label={admin.newPerson} onlyPeople onChoose={setPerson} />
            <Text>{admin.transferText}</Text>
            <Field label={admin.reason}>
                <Input value={reason} onChange={(_, { value }) => setReason(value)} />
            </Field>
        </FormDialog>
    );
}
