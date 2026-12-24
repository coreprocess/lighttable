import { makeStyles, tokens } from '@fluentui/react-components';
import { daysUntil } from '../language/formats.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { TwoLines } from '../ui/TwoLines.tsx';

/** An end this close stands out. */
const SOON_DAYS = 14;

const useStyles = makeStyles({
    soon: { fontWeight: tokens.fontWeightSemibold, color: tokens.colorPaletteDarkOrangeForeground1 },
});

/** When an artifact ends. */
export function EndCell({ time }: { time: string }) {
    const styles = useStyles();
    const { texts, formats } = useWords();
    const days = daysUntil(time);
    if (days >= SOON_DAYS) {
        return formats.day(time);
    }
    return (
        <TwoLines first={<span className={styles.soon}>{texts.common.inDays(days)}</span>} second={formats.day(time)} />
    );
}
