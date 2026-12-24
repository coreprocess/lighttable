import { expect, test } from 'vitest';
import { capitalised, createFormats, daysUntil } from './formats.ts';

const de = createFormats('de-DE');
const en = createFormats('en-GB');
const now = new Date(2026, 11, 24, 10).getTime();
const at = (...parts: [number, number, number, number, number]) => new Date(...parts).toISOString();

test('moments are named by the day', () => {
    expect(de.moment(at(2026, 11, 24, 9, 12), now)).toBe('heute, 09:12');
    expect(capitalised(en.moment(at(2026, 11, 23, 16, 40), now))).toBe('Yesterday, 16:40');
    expect(de.moment(at(2026, 11, 21, 7, 0), now)).toBe('21. Dezember, 07:00');
    expect(en.moment(at(2025, 11, 21, 7, 0), now)).toBe('21 December 2025, 07:00');
    expect(de.day(at(2027, 2, 24, 9, 0))).toBe('24. März 2027');
});

test('days are counted by midnights', () => {
    expect(daysUntil(at(2026, 11, 24, 23, 59), now)).toBe(0);
    expect(daysUntil(at(2026, 11, 25, 0, 1), now)).toBe(1);
    expect(daysUntil(at(2026, 11, 31, 1, 0), now)).toBe(7);
});

test('sizes have a unit that fits', () => {
    const plain = (text: string) => text.replace(/\u00a0/g, ' ');
    expect(plain(de.bytes(1_800_000))).toBe('1,8 MB');
    expect(plain(en.bytes(840_000))).toBe('840 kB');
    expect(plain(en.bytes(0))).toBe('0 byte');
    expect(plain(en.bytes(2_000_000_000))).toBe('2 GB');
    expect(plain(en.bytes(4_000_000_000_000))).toBe('4,000 GB');
});
