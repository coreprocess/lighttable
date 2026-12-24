import { expect, test } from 'vitest';
import { kindOf } from './kind.ts';

test('the first file says what an artifact is', () => {
    expect(kindOf({ start_path: 'report/index.HTML' })).toBe('report');
    expect(kindOf({ start_path: 'a.b/contract.pdf' })).toBe('pdf');
    expect(kindOf({ start_path: 'plan.jpeg' })).toBe('image');
    expect(kindOf({ start_path: 'README' })).toBe('file');
    expect(kindOf({ start_path: 'data.parquet' })).toBe('file');
    expect(kindOf({})).toBe('folder');
});
