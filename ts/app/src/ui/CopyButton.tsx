import { Button, type ButtonProps } from '@fluentui/react-components';
import { CheckmarkRegular } from '@fluentui/react-icons';
import { useState } from 'react';
import { useWords } from '../language/LanguageContext.tsx';

const CONFIRMED_MS = 2000;

type Props = { text: string; label: string; icon?: ButtonProps['icon']; appearance?: ButtonProps['appearance'] };

export function CopyButton({ text, label, icon, appearance }: Props) {
    const { texts } = useWords();
    const [isCopied, setIsCopied] = useState(false);
    const copy = async () => {
        await navigator.clipboard.writeText(text);
        setIsCopied(true);
        setTimeout(() => setIsCopied(false), CONFIRMED_MS);
    };
    return (
        <Button appearance={appearance} icon={isCopied ? <CheckmarkRegular /> : icon} onClick={copy}>
            <span aria-live="polite">{isCopied ? texts.common.copied : label}</span>
        </Button>
    );
}
