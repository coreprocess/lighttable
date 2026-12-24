import { makeStyles, tokens } from '@fluentui/react-components';
import type { ReactElement } from 'react';
import type { Kind } from './kind.ts';

const INK = tokens.colorNeutralForeground2;
const BRAND = tokens.colorBrandForeground1;
const SOFT = tokens.colorBrandBackground2;
const PAPER = tokens.colorNeutralBackground1;

const useStyles = makeStyles({
    frame: {
        display: 'block',
        flexShrink: 0,
        width: '58px',
        height: '48px',
        boxSizing: 'border-box',
        padding: '3px 5px',
        border: `1px solid ${tokens.colorNeutralStroke1}`,
        borderRadius: tokens.borderRadiusMedium,
        backgroundColor: tokens.colorNeutralBackground2,
    },
    art: { display: 'block' },
});

const PAGE = <rect x="12" y="4" width="21" height="31" fill={PAPER} stroke={INK} />;

const PICTURES: Record<Kind, ReactElement> = {
    report: (
        <>
            <rect x="7" y="6" width="22" height="3" fill={INK} />
            <path d="M9.5 22v11M17.5 16v17M25.5 19v14M33.5 13v20" stroke={BRAND} strokeWidth="5" />
        </>
    ),
    pdf: (
        <>
            {PAGE}
            <path d="M16 11h13M16 16h13M16 21h13M16 26h8" stroke={INK} strokeWidth="1.5" />
        </>
    ),
    image: (
        <>
            <rect x="4" y="5" width="37" height="29" fill={SOFT} />
            <circle cx="13" cy="13" r="3.5" fill={PAPER} />
            <path d="M4 34l12-13 9 9 6-6 10 10z" fill={BRAND} />
        </>
    ),
    sheet: (
        <>
            <rect x="7" y="7" width="31" height="26" fill={PAPER} stroke={INK} />
            <path d="M7 14h31M7 20h31M7 26h31M17 7v26M27 7v26" stroke={INK} />
        </>
    ),
    file: PAGE,
    folder: <path d="M6 11h12l3 4h18v18H6z" fill={SOFT} stroke={INK} />,
};

/** A small picture of the kind; it says nothing that the text beside it does not say. */
export function KindPicture({ kind }: { kind: Kind }) {
    const styles = useStyles();
    return (
        <span aria-hidden="true" className={styles.frame}>
            <svg className={styles.art} width="46" height="40" viewBox="0 0 45 39" aria-hidden="true">
                {PICTURES[kind]}
            </svg>
        </span>
    );
}
