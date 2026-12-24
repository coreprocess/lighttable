import { FluentProvider } from '@fluentui/react-components';
import { MutationCache, QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { errorKind, isFinalError } from '@this/lighttable-api/error.ts';
import { createBrowserRouter } from 'react-router';
import { RouterProvider } from 'react-router/dom';
import { LanguageProvider } from './language/LanguageContext.tsx';
import { SIGHT } from './queries.ts';
import { routes } from './routes.tsx';
import { SignInGate } from './signin/SignInGate.tsx';
import { useSystemTheme } from './theme.ts';
import { Notifications } from './ui/notify.tsx';

const ATTEMPTS = 3;

/** Everything is read again, except where a report on the page is loaded from. */
function readAgain() {
    return queryClient.invalidateQueries({ predicate: ({ queryKey }) => queryKey[0] !== SIGHT });
}

const queryClient: QueryClient = new QueryClient({
    defaultOptions: {
        queries: { retry: (failures, error) => failures < ATTEMPTS - 1 && !isFinalError(error) },
    },
    mutationCache: new MutationCache({
        // whoever changed something sees the result when the change is reported as done
        onSuccess: readAgain,
        // a conflict says that what the page shows is out of date
        onError: (error) => (errorKind(error) === 'conflict_error' ? readAgain() : undefined),
    }),
});

const router = createBrowserRouter(routes);

export function App() {
    return (
        <FluentProvider theme={useSystemTheme()}>
            <QueryClientProvider client={queryClient}>
                <LanguageProvider>
                    <Notifications>
                        <SignInGate>
                            <RouterProvider router={router} />
                        </SignInGate>
                    </Notifications>
                </LanguageProvider>
            </QueryClientProvider>
        </FluentProvider>
    );
}
