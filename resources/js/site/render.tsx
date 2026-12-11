/**
 * Renders public pages to HTML when content changes. The CMS writes a JSON list of
 * pages to stdin and reads the rendered pages from stdout, so no Node server runs
 * between publishes and visitors get plain, cacheable HTML.
 */

import { renderToStaticMarkup } from 'react-dom/server';
import './blocks/core';
import { render } from './blocks/render';
import Entry from './pages/Entry';
import NotFound from './pages/NotFound';
import Posts from './pages/Posts';
import type { PageRequest, PageResult } from './types';

export function renderPage(request: PageRequest): PageResult {
    let unrendered: string[] = [];
    let element;
    switch (request.page) {
        case 'entry': {
            const content = render(request.props.content);
            unrendered = [...content.unrendered].sort();
            element = <Entry {...request.props} html={content.html} />;
            break;
        }
        case 'posts':
            element = <Posts {...request.props} />;
            break;
        case 'not_found':
            element = <NotFound {...request.props} />;
            break;
    }
    return { path: request.path, html: `<!DOCTYPE html>${renderToStaticMarkup(element)}`, unrendered };
}

async function main() {
    let input = '';
    for await (const chunk of process.stdin) {
        input += String(chunk);
    }
    const { pages } = JSON.parse(input) as { pages: PageRequest[] };
    process.stdout.write(JSON.stringify({ pages: pages.map(renderPage) }));
}

if (process.argv[1]?.endsWith('render.js')) {
    void main();
}
