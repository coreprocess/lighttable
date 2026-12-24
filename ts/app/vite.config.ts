// The dev server and the build of the web interface. The API is handed on to the server, so that the page and the
// API share one origin, as they do in production.

import process from 'node:process';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const server = process.env.SERVER_URL ?? 'http://127.0.0.1:8080';
const paths = ['/v1', '/l/', '/content/', '/mcp', '/oauth/', '/.well-known/'];
const proxy = Object.fromEntries(paths.map((path) => [path, server]));
const port = Number(process.env.WEB_PORT ?? 5190);

export default defineConfig({
    plugins: [react()],
    // React and Fluent UI, which every page needs
    build: { chunkSizeWarningLimit: 900 },
    server: { host: '127.0.0.1', port, strictPort: true, proxy },
    preview: { host: '127.0.0.1', port, strictPort: true, proxy },
});
