import { Avatar, Divider, makeStyles, Subtitle2, Switch, Text } from '@fluentui/react-components';
import { BotRegular, EditRegular, LinkRegular, OrganizationRegular, PeopleRegular } from '@fluentui/react-icons';
import { useMutation } from '@tanstack/react-query';
import { answer } from '@this/lighttable-api/client.ts';
import type { ArtifactDetails, Grant, Pass, Recipient, Right } from '@this/lighttable-api/types.ts';
import { useState } from 'react';
import { useNavigate } from 'react-router';
import { api } from '../api.ts';
import { DirectoryField } from '../directory/DirectoryField.tsx';
import { useWords } from '../language/LanguageContext.tsx';
import { usePerson } from '../signin/SignInContext.ts';
import { CopyButton } from '../ui/CopyButton.tsx';
import { ErrorMessage } from '../ui/ErrorMessage.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';
import { ShareRow } from './ShareRow.tsx';
import { SidePanel } from './SidePanel.tsx';
import { includes, isLastEditor, recipientId, toRecipient } from './sharing.ts';

const useStyles = makeStyles({
    list: { margin: 0, padding: 0, listStyleType: 'none' },
    everyone: { display: 'flex', alignItems: 'center', gap: '10px', minHeight: '52px' },
    about: { flex: '1 1 0', minWidth: 0 },
});

/** To give somebody a right, or to take it away. */
type Change = { to: Recipient; right?: Right };

async function carryOut(id: string, { to, right }: Change) {
    const path = { id };
    if (right === undefined) {
        const query = { kind: to.kind, id: recipientId(to) };
        await answer(api.DELETE('/v1/artifacts/{id}/grants', { params: { path, query } }));
    } else {
        await answer(api.PUT('/v1/artifacts/{id}/grants', { params: { path }, body: { ...toRecipient(to), right } }));
    }
}

export function SharePanel({ artifact, onClose }: { artifact: ArtifactDetails; onClose: () => void }) {
    const styles = useStyles();
    const layout = useLayoutStyles();
    const { texts, formats } = useWords();
    const { share } = texts;
    const { me } = usePerson();
    const navigate = useNavigate();
    const { id, address, creator, grants, passes } = artifact;
    // what the person would take from themselves
    const [ownLoss, setOwnLoss] = useState<Change>();
    const change = useMutation({ mutationFn: (wanted: Change) => carryOut(id, wanted) });

    const isMe = ({ kind, id: holder }: { kind: string; id?: string }) => kind === 'person' && holder === me.id;
    const ask = (wanted: Change) => (isMe(wanted.to) ? setOwnLoss(wanted) : change.mutate(wanted));
    const confirmLoss = async () => {
        if (ownLoss !== undefined) {
            await carryOut(id, ownLoss);
        }
    };
    const everyone = grants.find(({ kind }) => kind === 'organisation');
    const people = grants.filter(({ kind }) => kind === 'person' || kind === 'group');
    const crews = grants.filter(({ kind }) => kind === 'crew');
    const givers = (crewId: string, right: Right) => {
        const given = passes.filter((pass) => pass.crew_id === crewId && includes(right, pass.right));
        const names = given.map(({ from_name }) => from_name);
        return names.length === 0 ? undefined : share.through(formats.names(names));
    };
    // crews that have it, or more of it, only through others: one row each, with the stronger right
    const reached = new Map<string, Pass>();
    for (const pass of passes) {
        const isListed = crews.some(
            (grant) => recipientId(grant) === pass.crew_id && includes(grant.right, pass.right)
        );
        if (!isListed && reached.get(pass.crew_id)?.right !== 'edit') {
            reached.set(pass.crew_id, pass);
        }
    }

    const detailOf = (grant: Grant): string | undefined => {
        if (grant.kind === 'group') {
            return share.allMembers;
        }
        if (isLastEditor(grants, grant)) {
            return isMe(grant) ? share.youOnlyEditor : share.onlyEditor;
        }
        return isMe(grant) ? share.youWithMail : (grant.mail ?? undefined);
    };
    const row = (grant: Grant) => {
        const { name, right, kind } = grant;
        const isFixed = isLastEditor(grants, grant);
        const picture =
            kind === 'group' ? (
                <Avatar shape="square" icon={<PeopleRegular />} />
            ) : (
                <Avatar name={name} color="brand" />
            );
        return (
            <ShareRow
                key={recipientId(grant)}
                picture={picture}
                name={name}
                detail={detailOf(grant)}
                right={right}
                isDisabled={change.isPending}
                onChange={isFixed ? undefined : (wanted) => ask({ to: grant, right: wanted })}
                onRemove={isFixed ? undefined : () => ask({ to: grant })}
            />
        );
    };
    const crewPicture = <Avatar shape="square" icon={<BotRegular />} />;
    const crewRow = (grant: Grant) => (
        <ShareRow
            key={recipientId(grant)}
            picture={crewPicture}
            name={grant.name}
            detail={[
                creator.kind === 'crew' && creator.id === recipientId(grant) ? share.created : undefined,
                givers(recipientId(grant), grant.right),
            ]
                .filter((part) => part !== undefined)
                .join(' · ')}
            right={grant.right}
            isDisabled={change.isPending}
            onChange={(right) => change.mutate({ to: grant, right })}
            onRemove={() => change.mutate({ to: grant })}
        />
    );
    return (
        <SidePanel title={share.title} onClose={onClose}>
            <DirectoryField
                label={share.add}
                isRepeated
                isDisabled={change.isPending}
                without={people.map(recipientId)}
                onChoose={(chosen) =>
                    chosen && change.mutate({ to: { kind: chosen.kind, id: chosen.id }, right: 'read' })
                }
            />
            <ErrorMessage error={change.error} />

            <section>
                <Subtitle2 as="h3">{share.people}</Subtitle2>
                <ul className={styles.list}>
                    {people.map(row)}
                    <li className={styles.everyone}>
                        <Avatar aria-hidden shape="square" icon={<OrganizationRegular />} />
                        <span className={styles.about}>
                            <div>{share.everyone}</div>
                            <div className={layout.small}>{share.everyoneHint}</div>
                        </span>
                        <Switch
                            aria-label={share.everyone}
                            checked={everyone !== undefined}
                            disabled={change.isPending}
                            onChange={(_, { checked }) =>
                                change.mutate({ to: { kind: 'organisation' }, right: checked ? 'read' : undefined })
                            }
                        />
                    </li>
                </ul>
            </section>

            <section>
                <Subtitle2 as="h3">{share.agents}</Subtitle2>
                {crews.length + passes.length === 0 && (
                    <div>
                        <Text className={layout.quiet}>{share.noCrew}</Text>
                    </div>
                )}
                <ul className={styles.list}>
                    {crews.map(crewRow)}
                    {[...reached.values()].map(({ crew_id, crew_name, right }) => (
                        <ShareRow
                            key={`through others: ${crew_id}`}
                            picture={crewPicture}
                            name={crew_name}
                            detail={givers(crew_id, right)}
                            right={right}
                            isDisabled={change.isPending}
                            onRemove={() => change.mutate({ to: { kind: 'crew', id: crew_id } })}
                        />
                    ))}
                </ul>
                {passes.length > 0 && <Text className={layout.small}>{share.throughHint}</Text>}
            </section>

            <Divider />
            <section className={layout.column}>
                <Subtitle2 as="h3">{share.give}</Subtitle2>
                <Text className={layout.quiet}>{share.giveHint}</Text>
                <div className={layout.row}>
                    <CopyButton text={address} label={texts.artifact.copyAddress} icon={<LinkRegular />} />
                    <CopyButton text={`${address}/edit`} label={share.copyEdit} icon={<EditRegular />} />
                </div>
            </section>

            {ownLoss !== undefined && (
                <FormDialog
                    title={ownLoss.right === undefined ? share.leaveQuestion : share.lowerQuestion}
                    submitLabel={ownLoss.right === undefined ? share.leave : share.lower}
                    submit={confirmLoss}
                    onDone={() => (ownLoss.right === undefined ? navigate('/') : onClose())}
                    onClose={() => setOwnLoss(undefined)}
                >
                    <Text>{ownLoss.right === undefined ? share.leaveText : share.lowerText}</Text>
                </FormDialog>
            )}
        </SidePanel>
    );
}
