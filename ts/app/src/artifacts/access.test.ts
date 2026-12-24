import type { Artifact, Grant } from '@this/lighttable-api/types.ts';
import { expect, test } from 'vitest';
import { en } from '../language/en.ts';
import { othersWithAccess, sharedBy } from './access.ts';

const person = (id: string, name: string): Grant => ({ kind: 'person', id, name, right: 'read' });
const sales: Grant = { kind: 'group', id: 'sales', name: 'Sales', right: 'read' };
const everyone: Grant = { kind: 'organisation', name: '', right: 'read' };
const crew: Grant = { kind: 'crew', id: 'ops', name: 'Ops', right: 'edit' };

function artifact(grants: Grant[], crews: string[] = []): Artifact {
    const from = { kind: 'person', id: 'ada' } as const;
    return {
        id: 'art_1',
        title: 'Report',
        address: 'https://lighttable.example.com/a/art_1',
        created_at: '2026-12-24T09:00:00Z',
        changed_at: '2026-12-24T09:00:00Z',
        expires_at: '2027-03-24T09:00:00Z',
        creator: { kind: 'person', id: 'ada', name: 'Ada' },
        is_own: true,
        is_open_to_people: true,
        right: 'edit',
        grants,
        passes: crews.map((id) => ({ crew_id: id, crew_name: id, from, from_name: 'Ada', right: 'read' })),
    };
}

test('a crew counts once, however it got its right', () => {
    const shared = artifact([person('ada', 'Ada'), person('ben', 'Ben'), sales, everyone, crew], ['ops', 'help']);
    const people = ['Ben', 'Sales', 'Everyone in the organisation'];
    expect(othersWithAccess(shared, 'ada', en)).toEqual({ people, crews: 2 });
    expect(othersWithAccess(artifact([person('ada', 'Ada')]), 'ada', en)).toEqual({ people: [], crews: 0 });
});

test('what was shared by name comes from a person, the rest from a team', () => {
    const from = (grants: Grant[]) => sharedBy({ ...artifact(grants), right: 'read' }, 'ben', en);
    expect(from([person('ben', 'Ben'), sales])).toBe('Ada');
    expect(from([everyone, sales])).toBe('Sales');
    expect(from([everyone])).toBe('Everyone in the organisation');
});

test('an editor is told the team that lets them edit', () => {
    const support: Grant = { kind: 'group', id: 'support', name: 'Support', right: 'edit' };
    expect(sharedBy(artifact([sales, support]), 'ben', en)).toBe('Support');
});
