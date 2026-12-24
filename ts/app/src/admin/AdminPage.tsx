import { makeStyles, mergeClasses, tokens } from '@fluentui/react-components';
import type { ReactNode } from 'react';
import { NavLink } from 'react-router';
import { useWords } from '../language/LanguageContext.tsx';
import { usePerson } from '../signin/SignInContext.ts';
import { EmptyNote } from '../ui/EmptyNote.tsx';
import { Page } from '../ui/Page.tsx';

const useStyles = makeStyles({
    links: { display: 'flex', gap: '8px', margin: '0 0 16px', padding: 0, listStyleType: 'none' },
    link: {
        display: 'inline-block',
        padding: '8px 14px',
        borderRadius: tokens.borderRadiusMedium,
        color: tokens.colorNeutralForeground1,
        textDecorationLine: 'none',
        ':hover': { backgroundColor: tokens.colorNeutralBackground1Hover },
        ':focus-visible': { outline: `2px solid ${tokens.colorStrokeFocus2}` },
    },
    active: {
        backgroundColor: tokens.colorBrandBackground2,
        color: tokens.colorBrandForeground2,
        fontWeight: tokens.fontWeightSemibold,
    },
});

type Props = { title: string; actions?: ReactNode; children: ReactNode };

/** A page of the administration, with the way to the others. */
export function AdminPage({ title, actions, children }: Props) {
    const styles = useStyles();
    const { texts } = useWords();
    const { me } = usePerson();
    if (!me.is_admin) {
        return (
            <Page title={title}>
                <EmptyNote>{texts.admin.onlyAdmins}</EmptyNote>
            </Page>
        );
    }
    const areas = [
        { to: '/admin', label: texts.admin.artifacts },
        { to: '/admin/terms', label: texts.admin.terms },
    ];
    const links = (
        <nav aria-label={texts.shell.admin}>
            <ul className={styles.links}>
                {areas.map(({ to, label }) => (
                    <li key={to}>
                        <NavLink
                            to={to}
                            end
                            className={({ isActive }) => mergeClasses(styles.link, isActive && styles.active)}
                        >
                            {label}
                        </NavLink>
                    </li>
                ))}
            </ul>
        </nav>
    );
    return (
        <Page title={title} actions={actions} before={links}>
            {children}
        </Page>
    );
}
