import { Button } from '@fluentui/react-components';
import { useRouteError } from 'react-router';
import { useWords } from '../language/LanguageContext.tsx';
import { ErrorMessage } from '../ui/ErrorMessage.tsx';
import { Page } from '../ui/Page.tsx';

/** In place of a page that failed. */
export function RouteError() {
    const { texts } = useWords();
    return (
        <Page title={texts.errors.pageFailed}>
            <ErrorMessage
                error={useRouteError()}
                actions={<Button onClick={() => window.location.reload()}>{texts.common.tryAgain}</Button>}
            />
        </Page>
    );
}
