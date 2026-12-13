/**
 * Renders public pages to HTML when content changes. The CMS writes a JSON list of
 * pages to stdin and reads the rendered pages from stdout, so no Node server runs
 * between publishes and visitors get plain, cacheable HTML.
 */

import type { ComponentType } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import './blocks/core';
import './blocks/dynamic';
import './blocks/query';
import './blocks/comments';
import { listed } from './blocks/query';
import { render } from './blocks/render';
import Archive from './pages/Archive';
import Message from './pages/Message';
import NotFound from './pages/NotFound';
import Page from './pages/Page';
import Post from './pages/Post';
import Search from './pages/Search';
import type { BlockData, EntryLayoutProps, EntryProps, Listed, PageRequest, PageResult } from './types';

/**
 * The starter layouts for entries, by the WordPress page template an entry was
 * given (such as `page-no-title`), else by its type. Add one here to give a page
 * template or a custom post type its own layout; anything else uses `Post`.
 */
const entryLayouts: Record<string, ComponentType<EntryLayoutProps>> = {
    page: Page,
    post: Post,
};

export function renderPage(request: PageRequest, data: BlockData): PageResult {
    const html = (element: React.ReactElement) => `<!DOCTYPE html>${renderToStaticMarkup(element)}`;
    switch (request.page) {
        case 'entry': {
            const props = request.props;
            const Layout = entryLayouts[props.entry.template ?? ''] ?? entryLayouts[props.entry.kind] ?? Post;
            const draw = (pageOf: Record<string, number>, paginated?: Map<string, number>) => {
                const entry = { ...props.entry, comments: props.comments, respond: props.respond };
                const content = render(props.content, { data, entry, pageOf, paginated });
                return { content, html: html(entryPage(Layout, props, content, data)) };
            };
            // Each other page of a paginated Query Loop is its own page, with the loop's other pages on their first.
            const paginated = new Map<string, number>();
            const first = draw({}, paginated);
            const variants = [...paginated].flatMap(([key, pages]) =>
                Array.from({ length: pages - 1 }, (_, i) => ({
                    query: `${key}=${i + 2}`,
                    html: draw({ [key]: i + 2 }).html,
                })),
            );
            return { path: request.path, html: first.html, unrendered: [...first.content.unrendered].sort(), variants };
        }
        case 'archive': {
            const posts = request.props.posts.map((id) => listed(data, id)).filter((p): p is Listed => p !== null);
            return {
                path: request.path,
                html: html(<Archive {...request.props} posts={posts} data={data} />),
                unrendered: [],
                variants: [],
            };
        }
        case 'search': {
            const posts = request.props.posts.map((id) => listed(data, id)).filter((p): p is Listed => p !== null);
            return {
                path: request.path,
                html: html(<Search {...request.props} posts={posts} />),
                unrendered: [],
                variants: [],
            };
        }
        case 'message':
            return {
                path: request.path,
                html: html(<Message {...request.props} />),
                unrendered: [],
                variants: [],
            };
        case 'not_found':
            return {
                path: request.path,
                html: html(<NotFound {...request.props} data={data} />),
                unrendered: [],
                variants: [],
            };
    }
}

function entryPage(
    Layout: ComponentType<EntryLayoutProps>,
    props: EntryProps,
    content: { html: string; css: string },
    data: BlockData,
) {
    return (
        <Layout {...props} html={content.html} css={content.css} listed={listed(data, props.entry.id)} data={data} />
    );
}

async function main() {
    let input = '';
    for await (const chunk of process.stdin) {
        input += String(chunk);
    }
    const { blocks, pages } = JSON.parse(input) as { blocks: BlockData; pages: PageRequest[] };
    process.stdout.write(JSON.stringify({ pages: pages.map((page) => renderPage(page, blocks)) }));
}

if (process.argv[1]?.endsWith('render.js')) {
    void main();
}
