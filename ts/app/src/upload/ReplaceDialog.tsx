import { Text } from '@fluentui/react-components';
import { useQuery } from '@tanstack/react-query';
import { errorKind } from '@this/lighttable-api/error.ts';
import type { ArtifactDetails } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { termsQuery } from '../queries.ts';
import { Hint } from '../ui/ErrorMessage.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';
import type { Selection } from './chosenFiles.ts';
import { FilePicker } from './FilePicker.tsx';
import { Sending, useSending } from './Sending.tsx';
import { upload } from './send.ts';

type Props = { artifact: ArtifactDetails; onDone: () => void; onClose: () => void };

export function ReplaceDialog({ artifact, onDone, onClose }: Props) {
    const layout = useLayoutStyles();
    const { texts } = useWords();
    const terms = useQuery(termsQuery);
    const [selection, setSelection] = useState<Selection>();
    // the version the person saw when they decided to replace it
    const [basedOn] = useState(artifact.current?.number);
    const { sent, run } = useSending();

    const submit = async () => {
        if (selection === undefined) {
            throw new Hint(texts.upload.chooseFirst);
        }
        try {
            await run((signal, onProgress) => upload({ id: artifact.id, basedOn, selection, signal, onProgress }));
        } catch (error) {
            if (errorKind(error) === 'conflict_error') {
                throw new Hint(texts.upload.replacedMeanwhile, { cause: error });
            }
            throw error;
        }
    };
    const days = terms.data?.version_days;
    const hint = days === 0 ? texts.upload.replaceHintAtOnce : texts.upload.replaceHint(texts.common.days(days ?? 0));
    return (
        <FormDialog
            title={texts.upload.replaceTitle}
            submitLabel={texts.upload.replace}
            submit={submit}
            onDone={onDone}
            onClose={onClose}
        >
            <Text className={layout.quiet}>{texts.upload.replaceFor(artifact.title)}</Text>
            <FilePicker selection={selection} isDisabled={sent !== undefined} onSelect={setSelection} />
            {artifact.current && days !== undefined && <Text className={layout.quiet}>{hint}</Text>}
            <Sending sent={sent} selection={selection} />
        </FormDialog>
    );
}
