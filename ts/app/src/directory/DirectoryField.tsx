import { Combobox, Field, Option, type OptionOnSelectData } from '@fluentui/react-components';
import { useQuery } from '@tanstack/react-query';
import type { Found } from '@this/lighttable-api/types.ts';
import { useEffect, useState } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { directoryQuery } from '../queries.ts';
import { ErrorMessage } from '../ui/ErrorMessage.tsx';

const MIN_CHARS = 2;
const PAUSE_MS = 250;

export type Chosen = { kind: 'person' | 'group'; id: string; name: string };

type Entry = Chosen & { detail: string };

function entriesOf({ people, groups }: Found, team: string): Entry[] {
    return [
        ...people.map(({ id, name, mail }) => ({ kind: 'person' as const, id, name, detail: mail ?? '' })),
        ...groups.map(({ id, name }) => ({ kind: 'group' as const, id, name, detail: team })),
    ];
}

/** What was typed, a moment after the last key. */
function useSettled(text: string): string {
    const [settled, setSettled] = useState(text);
    useEffect(() => {
        const timer = setTimeout(() => setSettled(text), PAUSE_MS);
        return () => clearTimeout(timer);
    }, [text]);
    return settled;
}

type Props = {
    label: string;
    /** Leaves out teams. */
    onlyPeople?: boolean;
    /** Those one cannot choose, because they are there already. */
    without?: string[];
    /** Empties the field after each choice, for choosing one after the other. */
    isRepeated?: boolean;
    isDisabled?: boolean;
    onChoose: (chosen: Chosen | undefined) => void;
};

/** Finds people and teams of the organisation while one types. */
export function DirectoryField(props: Props) {
    const { label, onlyPeople = false, without = [], isRepeated = false, isDisabled = false, onChoose } = props;
    const { texts } = useWords();
    const { share } = texts;
    const [text, setText] = useState('');
    const [isOpen, setIsOpen] = useState(false);
    const wanted = useSettled(text.trim());
    const isLongEnough = wanted.length >= MIN_CHARS;
    const { data, error } = useQuery({ ...directoryQuery(wanted), enabled: isLongEnough });
    const all = data === undefined || !isLongEnough ? [] : entriesOf(data, share.team);
    const entries = all.filter(({ kind, id }) => !without.includes(id) && !(onlyPeople && kind === 'group'));

    const choose = ({ optionValue }: OptionOnSelectData) => {
        const chosen = entries.find(({ id }) => id === optionValue);
        if (chosen !== undefined) {
            setText(isRepeated ? '' : chosen.name);
            onChoose({ kind: chosen.kind, id: chosen.id, name: chosen.name });
        }
    };
    const nothing = isLongEnough && data !== undefined ? share.nobodyFound : share.typeMore;
    return (
        <>
            <Field label={label}>
                <Combobox
                    freeform
                    autoComplete="off"
                    disabled={isDisabled}
                    placeholder={share.placeholder}
                    value={text}
                    selectedOptions={[]}
                    open={isOpen}
                    onOpenChange={(_, { open }) => setIsOpen(open)}
                    onChange={(event) => {
                        setText(event.target.value);
                        setIsOpen(true);
                        onChoose(undefined);
                    }}
                    onOptionSelect={(_, chosen) => choose(chosen)}
                >
                    {entries.map(({ id, name, detail }) => (
                        <Option key={id} value={id} text={name} checkIcon={null}>
                            {detail === '' ? name : `${name} · ${detail}`}
                        </Option>
                    ))}
                    {entries.length === 0 && (
                        <Option key="nothing" disabled value="" text={nothing} checkIcon={null}>
                            {nothing}
                        </Option>
                    )}
                </Combobox>
            </Field>
            <ErrorMessage error={error} />
        </>
    );
}
