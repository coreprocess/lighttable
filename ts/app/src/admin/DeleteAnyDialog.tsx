import { Field, Input, Text } from '@fluentui/react-components';
import { DeleteRegular } from '@fluentui/react-icons';
import { answer } from '@this/lighttable-api/client.ts';
import type { Overview } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { api } from '../api.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { Hint } from '../ui/ErrorMessage.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { useNotify } from '../ui/notify.tsx';

export function DeleteAnyDialog({ artifact, onClose }: { artifact: Overview; onClose: () => void }) {
    const { texts } = useWords();
    const notify = useNotify();
    const [reason, setReason] = useState('');
    const submit = async () => {
        if (reason.trim() === '') {
            throw new Hint(texts.admin.reasonFirst);
        }
        const params = { path: { id: artifact.id }, query: { reason } };
        await answer(api.DELETE('/v1/admin/artifacts/{id}', { params }));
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
            <Field label={texts.admin.reason}>
                <Input value={reason} onChange={(_, { value }) => setReason(value)} />
            </Field>
        </FormDialog>
    );
}
