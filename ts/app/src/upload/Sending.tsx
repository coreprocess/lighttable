import { ProgressBar, Text } from '@fluentui/react-components';
import { useEffect, useRef, useState } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { type Selection, totalBytes } from './chosenFiles.ts';

/** How much was sent, and what stops the rest when the window is closed. */
export function useSending() {
    const [sent, setSent] = useState<number>();
    const stop = useRef<AbortController>(undefined);
    useEffect(() => () => stop.current?.abort(), []);

    /** Calls it with what it has to report to; afterwards nothing is on its way any more. */
    const run = async <T,>(send: (signal: AbortSignal, onProgress: (bytes: number) => void) => Promise<T>) => {
        const controller = new AbortController();
        stop.current = controller;
        setSent(0);
        try {
            return await send(controller.signal, setSent);
        } finally {
            setSent(undefined);
        }
    };
    return { sent, run };
}

export function Sending({ sent, selection }: { sent?: number; selection?: Selection }) {
    const { texts, formats } = useWords();
    if (sent === undefined || selection === undefined) {
        return null;
    }
    const all = totalBytes(selection);
    const label = texts.upload.progress(formats.bytes(sent), formats.bytes(all));
    return (
        <div>
            {/* without a value for empty files, which are sent in no time */}
            <ProgressBar aria-label={label} value={all === 0 ? undefined : sent / all} />
            <Text size={200}>{label}</Text>
        </div>
    );
}
