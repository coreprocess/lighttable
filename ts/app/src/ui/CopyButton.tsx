import { Button, type ButtonProps } from '@fluentui/react-components';
import { CheckmarkRegular } from '@fluentui/react-icons';
import { useState } from 'react';
import { useWords } from '../language/LanguageContext.tsx';

const CONFIRMED_MS = 2000;

type Props = { text: string; label: string; icon?: ButtonProps['icon']; appearance?: ButtonProps['appearance'] };

export function CopyButton({ text, label, icon, appearance }: Props) {
    const { texts } = useWords();
    const [outcome, setOutcome] = useState<'copied' | 'notCopied'>();
    const copy = async () => {
        // browsers ask people whether a page may do this
        const done = navigator.clipboard.writeText(text).then(
            () => 'copied' as const,
            () => 'notCopied' as const
        );
        setOutcome(await done);
        setTimeout(() => setOutcome(undefined), CONFIRMED_MS);
    };
    return (
        <Button appearance={appearance} icon={outcome === 'copied' ? <CheckmarkRegular /> : icon} onClick={copy}>
            <span aria-live="polite">{outcome === undefined ? label : texts.common[outcome]}</span>
        </Button>
    );
}
