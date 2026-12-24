import type { Sight } from '@this/lighttable-api/types.ts';
import { useEffect, useRef, useState } from 'react';
import { useWords } from '../language/LanguageContext.tsx';
import { FormDialog } from '../ui/FormDialog.tsx';
import { ExternalLinkDialog } from './ExternalLinkDialog.tsx';
import { downloadAddress, toRequest } from './viewer.ts';

type Props = { className: string; label: string; address: string; sight: Sight };

/** So long can a click count for browsers. */
const CLICK_COUNTS_MS = 5000;
const OWN_INPUT = ['pointerdown', 'pointerup', 'keydown'] as const;

function save(address: string) {
    const link = document.createElement('a');
    link.href = address;
    link.download = '';
    link.click();
}

/**
 * A page of an artifact, cut off from everything: it has no origin, loads only files of the artifact, and what leads
 * out of it goes through this component.
 */
export function ReportFrame({ className, label, address, sight }: Props) {
    const frame = useRef<HTMLIFrameElement>(null);
    const { texts } = useWords();
    const [target, setTarget] = useState<URL>();
    // the file a report wants to save while it is open whether the person clicked in it
    const [offered, setOffered] = useState<string>();
    // when the person last used this page itself, like the link that led here; the frame's events do not arrive here
    const ownInput = useRef(Number.NEGATIVE_INFINITY);
    useEffect(() => {
        const note = () => {
            ownInput.current = performance.now();
        };
        if (navigator.userActivation.isActive) {
            note();
        }
        for (const name of OWN_INPUT) {
            window.addEventListener(name, note, true);
        }
        return () => {
            for (const name of OWN_INPUT) {
                window.removeEventListener(name, note, true);
            }
        };
    }, []);
    useEffect(() => {
        const listen = ({ source, data }: MessageEvent<unknown>) => {
            // null is nobody's window, and what a message has whose window is gone
            if (source === null || source !== frame.current?.contentWindow) {
                return;
            }
            const request = toRequest(data);
            if (request?.type === 'open') {
                setTarget(request.url);
            } else if (
                request?.type === 'save' &&
                // a click in the frame counts for this page, too; without one a report saves nothing
                navigator.userActivation.isActive &&
                sight.files.some(({ path }) => path === request.path)
            ) {
                if (performance.now() - ownInput.current > CLICK_COUNTS_MS) {
                    save(downloadAddress(sight.base, request.path));
                } else {
                    setOffered(request.path);
                }
            }
        };
        window.addEventListener('message', listen);
        return () => window.removeEventListener('message', listen);
    }, [sight]);
    return (
        <>
            <iframe
                ref={frame}
                className={className}
                title={label}
                src={address}
                sandbox="allow-scripts"
                referrerPolicy="no-referrer"
            />
            {target !== undefined && <ExternalLinkDialog target={target} onClose={() => setTarget(undefined)} />}
            {offered !== undefined && (
                <FormDialog
                    title={texts.saveFile.title}
                    submitLabel={texts.saveFile.save}
                    submit={async () => save(downloadAddress(sight.base, offered))}
                    onClose={() => setOffered(undefined)}
                >
                    {texts.saveFile.text(offered)}
                </FormDialog>
            )}
        </>
    );
}
