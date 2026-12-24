import { Avatar, makeStyles, Spinner, Text, tokens } from '@fluentui/react-components';
import { LockClosedRegular } from '@fluentui/react-icons';
import { useQuery } from '@tanstack/react-query';
import { useWords } from '../language/LanguageContext.tsx';
import { contactsQuery } from '../queries.ts';
import { usePerson } from '../signin/SignInContext.ts';
import { ErrorMessage } from '../ui/ErrorMessage.tsx';
import { Page } from '../ui/Page.tsx';
import { TwoLines } from '../ui/TwoLines.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';

const useStyles = makeStyles({
    picture: { fontSize: '36px', color: tokens.colorBrandForeground1 },
    people: { display: 'flex', flexDirection: 'column', gap: '8px', margin: 0, padding: 0, listStyleType: 'none' },
    person: {
        display: 'flex',
        alignItems: 'center',
        gap: '12px',
        padding: '12px 14px',
        overflowWrap: 'anywhere',
        backgroundColor: tokens.colorNeutralBackground1,
        border: `1px solid ${tokens.colorNeutralStroke2}`,
        borderRadius: tokens.borderRadiusMedium,
    },
});

/** In place of an artifact one cannot open: whom to ask. */
export function NoAccess({ id }: { id: string }) {
    const styles = useStyles();
    const layout = useLayoutStyles();
    const { texts } = useWords();
    const { me } = usePerson();
    const { data: contacts, error, isPending } = useQuery(contactsQuery(id));
    return (
        <Page title={texts.noAccess.title} before={<LockClosedRegular className={styles.picture} />} isNarrow>
            {isPending && <Spinner label={texts.common.loading} />}
            <ErrorMessage error={error} />
            {contacts !== undefined && contacts.length > 0 && (
                <>
                    <Text>{texts.noAccess.ask(contacts.length)}</Text>
                    <ul className={styles.people}>
                        {contacts.map(({ name, mail }) => (
                            <li key={`${name} ${mail}`} className={styles.person}>
                                <Avatar name={name} color="brand" aria-hidden />
                                {mail ? (
                                    <TwoLines
                                        first={<strong>{name}</strong>}
                                        second={<a href={`mailto:${mail}`}>{mail}</a>}
                                    />
                                ) : (
                                    <strong>{name}</strong>
                                )}
                            </li>
                        ))}
                    </ul>
                </>
            )}
            <Text className={layout.quiet}>{texts.noAccess.signedInAs(me.name)}</Text>
        </Page>
    );
}
