// Who may do what with an artifact, as the share panel shows it.

import type { Grant, Recipient, Right } from '@this/lighttable-api/types.ts';

/** There is always a person who can edit; the right of the last one cannot be changed. */
export function isLastEditor(grants: Grant[], grant: Grant): boolean {
    const editors = grants.filter(({ kind, right }) => kind === 'person' && right === 'edit');
    return editors.length === 1 && editors[0] === grant;
}

/** Whether whoever has the first right may do what the second one allows. */
export function includes(right: Right, other: Right): boolean {
    return right === 'edit' || other === 'read';
}

export function toRecipient(to: Recipient): Recipient {
    return to.kind === 'organisation' ? { kind: to.kind } : { kind: to.kind, id: to.id };
}

export function recipientId(to: Recipient): string {
    return to.kind === 'organisation' ? '' : to.id;
}
