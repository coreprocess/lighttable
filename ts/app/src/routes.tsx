import { Spinner } from '@fluentui/react-components';
import type { ComponentType } from 'react';
import type { RouteObject } from 'react-router';
import { ArtifactsPage } from './artifacts/ArtifactsPage.tsx';
import { NotFoundPage } from './shell/NotFoundPage.tsx';
import { RouteError } from './shell/RouteError.tsx';
import { Shell } from './shell/Shell.tsx';

/** A page whose code is loaded when someone opens it. */
function page(path: string, load: () => Promise<ComponentType>): RouteObject {
    return { path, lazy: async () => ({ Component: await load() }) };
}

const artifactPage = async () => (await import('./artifact/ArtifactPage.tsx')).ArtifactPage;

export const routes: RouteObject[] = [
    {
        errorElement: <RouteError />,
        hydrateFallbackElement: <Spinner />,
        children: [
            page('a/:id', artifactPage),
            // the address for editing is for agents; people have the rights they have
            page('a/:id/edit', artifactPage),
            {
                element: <Shell />,
                children: [
                    { index: true, element: <ArtifactsPage key="mine" view="mine" /> },
                    { path: 'shared', element: <ArtifactsPage key="shared" view="shared" /> },
                    page('connect', async () => (await import('./connect/ConnectPage.tsx')).ConnectPage),
                    page('admin', async () => (await import('./admin/OverviewPage.tsx')).OverviewPage),
                    page('admin/terms', async () => (await import('./admin/TermsPage.tsx')).TermsPage),
                    { path: '*', element: <NotFoundPage /> },
                ],
            },
        ],
    },
];
