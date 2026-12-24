import { Button, Input, makeStyles, Text, tokens } from '@fluentui/react-components';
import { useMutation, useQuery } from '@tanstack/react-query';
import { answer } from '@this/lighttable-api/client.ts';
import type { Terms } from '@this/lighttable-api/types.ts';
import { useId, useState } from 'react';
import { api } from '../api.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { termsQuery } from '../queries.ts';
import { ErrorMessage } from '../ui/ErrorMessage.tsx';
import { Loaded } from '../ui/Loaded.tsx';
import { useNotify } from '../ui/notify.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';
import { AdminPage } from './AdminPage.tsx';

const useStyles = makeStyles({
    form: { display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: '16px', maxWidth: '720px' },
    rows: {
        alignSelf: 'stretch',
        backgroundColor: tokens.colorNeutralBackground1,
        border: `1px solid ${tokens.colorNeutralStroke2}`,
        borderRadius: tokens.borderRadiusLarge,
    },
    row: {
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: '8px 16px',
        padding: '16px 20px',
        borderTop: `1px solid ${tokens.colorNeutralStroke2}`,
        ':first-child': { borderTopStyle: 'none' },
    },
    about: { flex: '1 1 260px' },
    value: { display: 'flex', alignItems: 'center', gap: '10px' },
    input: { width: '92px' },
    unit: { minWidth: '56px' },
});

type Row = { name: keyof Terms; label: string; hint: string; unit: string; min: number };

function TermsForm({ terms }: { terms: Terms }) {
    const styles = useStyles();
    const layout = useLayoutStyles();
    const { texts } = useWords();
    const { admin } = texts;
    const notify = useNotify();
    const id = useId();
    // as typed: an empty field is no number yet
    const [values, setValues] = useState({
        private_hours: `${terms.private_hours}`,
        shared_days: `${terms.shared_days}`,
        version_days: `${terms.version_days}`,
    });
    const save = useMutation({
        mutationFn: () => {
            const body = {
                private_hours: Number(values.private_hours),
                shared_days: Number(values.shared_days),
                version_days: Number(values.version_days),
            };
            return answer(api.PUT('/v1/admin/terms', { body }));
        },
        onSuccess: () => notify(texts.common.saved),
    });
    const rows: Row[] = [
        {
            name: 'private_hours',
            label: admin.privateHours,
            hint: admin.privateHoursHint,
            unit: admin.hours,
            min: 1,
        },
        { name: 'shared_days', label: admin.sharedDays, hint: admin.sharedDaysHint, unit: admin.days, min: 1 },
        { name: 'version_days', label: admin.versionDays, hint: admin.versionDaysHint, unit: admin.days, min: 0 },
    ];
    return (
        <form
            className={styles.form}
            onSubmit={(event) => {
                event.preventDefault();
                save.mutate();
            }}
        >
            <div className={styles.rows}>
                {rows.map(({ name, label, hint, unit, min }) => (
                    <div key={name} className={styles.row}>
                        <div className={styles.about}>
                            <label htmlFor={`${id}-${name}`}>
                                <strong>{label}</strong>
                            </label>
                            <div id={`${id}-${name}-hint`} className={layout.quiet}>
                                {hint}
                            </div>
                        </div>
                        <div className={styles.value}>
                            <Input
                                id={`${id}-${name}`}
                                aria-describedby={`${id}-${name}-hint ${id}-${name}-unit`}
                                className={styles.input}
                                type="number"
                                min={min}
                                required
                                value={values[name]}
                                onChange={(_, { value }) => setValues({ ...values, [name]: value })}
                            />
                            <span id={`${id}-${name}-unit`} className={styles.unit}>
                                {unit}
                            </span>
                        </div>
                    </div>
                ))}
            </div>
            <Text className={layout.quiet}>{admin.termsHint}</Text>
            <ErrorMessage error={save.error} />
            <Button appearance="primary" type="submit" disabled={save.isPending}>
                {texts.common.save}
            </Button>
        </form>
    );
}

export function TermsPage() {
    const { texts } = useWords();
    const query = useQuery(termsQuery);
    return (
        <AdminPage title={texts.admin.terms}>
            <Loaded query={query}>{(terms) => <TermsForm terms={terms} />}</Loaded>
        </AdminPage>
    );
}
