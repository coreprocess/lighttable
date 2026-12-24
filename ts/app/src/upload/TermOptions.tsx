import { useWords } from '../language/LanguageContext.tsx';

const DAY = 24;
const SHORTER_DAYS = [1, 30];

/** The longest term first, which the server takes when none is named; then the shorter ones in hours. */
export function TermOptions({ longestDays }: { longestDays?: number }) {
    const { texts } = useWords();
    const shorter = SHORTER_DAYS.filter((days) => longestDays === undefined || days < longestDays);
    return (
        <>
            <option value="">{longestDays === undefined ? '' : texts.common.days(longestDays)}</option>
            {shorter.toReversed().map((days) => (
                <option key={days} value={days * DAY}>
                    {days === 1 ? texts.upload.hours24 : texts.common.days(days)}
                </option>
            ))}
        </>
    );
}
