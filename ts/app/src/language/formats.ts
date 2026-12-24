// Dates and sizes in the words of a language.

const DAY_MS = 24 * 60 * 60 * 1000;
const UNITS = ['byte', 'kilobyte', 'megabyte', 'gigabyte'];

export type Formats = ReturnType<typeof createFormats>;

function startOfDay(time: number): number {
    return new Date(time).setHours(0, 0, 0, 0);
}

/** How many midnights lie between now and then. */
export function daysUntil(time: string, now = Date.now()): number {
    // rounded, because two days a year have another length
    return Math.round((startOfDay(new Date(time).getTime()) - startOfDay(now)) / DAY_MS);
}

export function createFormats(locale: string) {
    const clock = new Intl.DateTimeFormat(locale, { timeStyle: 'short' });
    const day = new Intl.DateTimeFormat(locale, { dateStyle: 'long' });
    const dayOfYear = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'long' });
    const relative = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });
    const names = new Intl.ListFormat(locale);
    const units = UNITS.map(
        (unit) =>
            new Intl.NumberFormat(locale, { style: 'unit', unit, unitDisplay: 'short', maximumSignificantDigits: 3 })
    );

    return {
        /** "24 March 2027" */
        day: (time: string) => day.format(new Date(time)),
        /** "today, 09:12", "21 December, 07:00", and with the year when it is another one. */
        moment(time: string, now = Date.now()): string {
            const date = new Date(time);
            const days = daysUntil(time, now);
            const isThisYear = date.getFullYear() === new Date(now).getFullYear();
            const name =
                days === 0 || days === -1 ? relative.format(days, 'day') : (isThisYear ? dayOfYear : day).format(date);
            return `${name}, ${clock.format(date)}`;
        },
        /** In thousands, as limits are given: "1.8 MB". */
        bytes(bytes: number): string {
            const step = Math.min(Math.floor(Math.log10(Math.max(bytes, 1)) / 3), UNITS.length - 1);
            // the last unit has no next one
            return units[step]?.format(bytes / 1000 ** step) ?? `${bytes}`;
        },
        names: (all: string[]) => names.format(all),
    };
}

/** For the beginning of a cell or a sentence. */
export function capitalised(text: string): string {
    return text.charAt(0).toLocaleUpperCase() + text.slice(1);
}
