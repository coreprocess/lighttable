import { makeStyles, tokens } from '@fluentui/react-components';
import type { ReactNode } from 'react';

export const NARROW = '@media (max-width: 720px)';

const useStyles = makeStyles({
    frame: {
        backgroundColor: tokens.colorNeutralBackground1,
        border: `1px solid ${tokens.colorNeutralStroke2}`,
        borderRadius: tokens.borderRadiusLarge,
        overflow: 'hidden',
    },
    table: { width: '100%', tableLayout: 'fixed', borderCollapse: 'collapse', [NARROW]: { display: 'block' } },
    head: { [NARROW]: { display: 'none' } },
    body: { [NARROW]: { display: 'block' } },
    column: {
        padding: '12px 16px',
        textAlign: 'left',
        fontWeight: tokens.fontWeightSemibold,
        color: tokens.colorNeutralForeground2,
    },
    row: {
        borderTop: `1px solid ${tokens.colorNeutralStroke2}`,
        [NARROW]: { display: 'block', padding: '12px 16px', ':first-child': { borderTopStyle: 'none' } },
    },
    cell: {
        padding: '12px 16px',
        textAlign: 'left',
        fontWeight: tokens.fontWeightRegular,
        verticalAlign: 'middle',
        overflowWrap: 'anywhere',
        [NARROW]: { display: 'block', padding: '2px 0' },
    },
    /** The columns are gone on a phone, so each value says what it is. */
    label: { display: 'none', color: tokens.colorNeutralForeground2, [NARROW]: { display: 'inline' } },
});

/** The first column names the row. */
export type Column<T> = { label: string; width: number; cell: (item: T) => ReactNode; isPlain?: boolean };

type Props<T> = { label: string; columns: Column<T>[]; items: T[] };

/** A table that becomes a list of cards where it is narrow. */
export function DataTable<T extends { id: string }>({ label, columns, items }: Props<T>) {
    const styles = useStyles();
    return (
        <div className={styles.frame}>
            <table className={styles.table} aria-label={label}>
                <thead className={styles.head}>
                    <tr>
                        {columns.map((column) => (
                            <th
                                key={column.label}
                                scope="col"
                                className={styles.column}
                                style={{ width: `${column.width}%` }}
                            >
                                {column.label}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody className={styles.body}>
                    {items.map((item) => (
                        <tr key={item.id} className={styles.row}>
                            {columns.map((column, index) =>
                                index === 0 ? (
                                    <th key={column.label} scope="row" className={styles.cell}>
                                        {column.cell(item)}
                                    </th>
                                ) : (
                                    <td key={column.label} className={styles.cell}>
                                        {!column.isPlain && <span className={styles.label}>{column.label}: </span>}
                                        {column.cell(item)}
                                    </td>
                                )
                            )}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}
