// Who can open an artifact, in short.

import type { Artifact, Grant } from '@this/lighttable-api/types.ts';
import type { Texts } from '../language/en.ts';

/** The name of whom something is shared with; the whole organisation has none of its own. */
export function recipientName(grant: Grant, texts: Texts): string {
    return grant.kind === 'organisation' ? texts.lists.everyone : grant.name;
}

/** Everyone but the person who looks: people and teams by name, crews as a number. */
export function othersWithAccess({ grants, passes }: Artifact, myId: string, texts: Texts) {
    const others = grants.filter((grant) => !(grant.kind === 'person' && grant.id === myId));
    const people = others.filter(({ kind }) => kind !== 'crew').map((grant) => recipientName(grant, texts));
    const crews = new Set(others.flatMap((grant) => (grant.kind === 'crew' ? [grant.id] : [])));
    for (const { crew_id } of passes) {
        crews.add(crew_id);
    }
    return { people, crews: crews.size };
}

/** By whom, or through which team, something reached the person who looks. */
export function sharedBy({ creator, grants, right }: Artifact, myId: string, texts: Texts): string {
    if (grants.some((grant) => grant.kind === 'person' && grant.id === myId)) {
        return creator.name;
    }
    // editors see the groups of others, too; theirs gives them the right they have
    const group =
        grants.find((grant) => grant.kind === 'group' && grant.right === right) ??
        grants.find(({ kind }) => kind === 'organisation');
    return group === undefined ? creator.name : recipientName(group, texts);
}
