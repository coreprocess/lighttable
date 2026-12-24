import { useWords } from '../language/LanguageContext.tsx';
import { EmptyNote } from '../ui/EmptyNote.tsx';
import { Page } from '../ui/Page.tsx';
import { TextLink } from '../ui/TextLink.tsx';

/** For an address that belongs to no page. */
export function NotFoundPage() {
    const { texts } = useWords();
    return (
        <Page title={texts.shell.notFound}>
            <EmptyNote>
                {texts.shell.notFoundText} <TextLink to="/">{texts.common.toOverview}</TextLink>
            </EmptyNote>
        </Page>
    );
}
