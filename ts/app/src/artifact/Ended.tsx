import { Text } from '@fluentui/react-components';
import { useWords } from '../language/LanguageContext.tsx';
import { Page } from '../ui/Page.tsx';
import { TextLink } from '../ui/TextLink.tsx';

/** In place of an artifact that is gone. */
export function Ended({ isExpired, at }: { isExpired: boolean; at?: string }) {
    const { texts, formats } = useWords();
    return (
        <Page title={isExpired ? texts.ended.expired : texts.ended.deleted} isNarrow>
            {at !== undefined && <Text>{texts.ended.text(formats.day(at))}</Text>}
            <TextLink to="/">{texts.common.toOverview}</TextLink>
        </Page>
    );
}
