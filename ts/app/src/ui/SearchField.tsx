import { makeStyles, SearchBox } from '@fluentui/react-components';
import { useEffect, useState } from 'react';

const PAUSE_MS = 250;
const useStyles = makeStyles({ field: { width: '320px', maxWidth: '100%' } });

type Props = { label: string; onSearch: (text: string) => void };

/** Says what to look for as soon as the person stops typing. */
export function SearchField({ label, onSearch }: Props) {
    const [text, setText] = useState('');
    useEffect(() => {
        const timer = setTimeout(() => onSearch(text.trim()), PAUSE_MS);
        return () => clearTimeout(timer);
    }, [text, onSearch]);
    return (
        <SearchBox
            className={useStyles().field}
            aria-label={label}
            placeholder={label}
            value={text}
            onChange={(_, data) => setText(data.value)}
        />
    );
}
