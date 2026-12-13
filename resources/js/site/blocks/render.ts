/**
 * Renders a parsed block tree to the HTML visitors get, with a component for each
 * block type that needs one.
 *
 * Most blocks need no component: WordPress saved their final HTML, so a block
 * renders as that HTML with its inner blocks rendered in place. A block that saved
 * no HTML is dynamic, and renders only when a component is registered for it;
 * otherwise it's left out and named in `unrendered`.
 */

import type { ReactNode } from 'react';
import type { BlockData, Comment, CurrentEntry, Listed } from '../types';
import { isValidElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { Styles } from './layout';
import { applyLayout, stylesheet } from './layout';
import type { Attributes, Block } from './parse';
import { parse } from './parse';

export interface BlockProps {
    block: Block;
    attrs: Attributes;
    /** The block's saved HTML with its inner blocks rendered in place: what it renders without a component. */
    html: string;
    /** Only the inner blocks, rendered. */
    innerBlocks: string;
    context: BlockContext;
    /** Renders more block content inside this block, such as the menu a navigation block shows. */
    renderContent: (content: string) => string;
    /** Renders the block's saved HTML and inner blocks again, with the inner blocks seeing a different context, such as each post of a Query Loop. */
    renderInner: (context: Partial<BlockContext>) => string;
}

/** What dynamic blocks read: the site's content, the page's entry, and the blocks this one is inside. */
export interface BlockContext {
    data: BlockData;
    entry: CurrentEntry | null;
    /** Names of the blocks this one is inside, outermost first. */
    ancestors: string[];
    /** The Query Loop this block is inside: the posts on its current page. */
    query: QueryPage | null;
    /** The arrows and labels of the Query Pagination this block is inside. */
    pagination: { arrow: string; showLabel: boolean } | null;
    /** Which page each Query Loop shows, by its URL parameter such as `query-1-page`. Others show their first. */
    pageOf: Record<string, number>;
    /** Each paginated Query Loop's parameter and number of pages, so the renderer can draw its other pages. */
    paginated: Map<string, number>;
    /** The comment a Comment Template is rendering, for the comment blocks inside it. */
    comment: Comment | null;
    /** Counts IDs handed out on this page, as WordPress's wp_unique_id does, so each render is the same. */
    ids: { next: number };
}

export interface QueryPage {
    posts: Listed[];
    /** The URL parameter that picks its page, such as `query-1-page`. */
    key: string;
    page: number;
    pages: number;
}

const emptyData: BlockData = {
    name: '',
    tagline: '',
    front_page_id: null,
    posts: [],
    pages: [],
    authors: {},
    posts_per_page: 10,
    comment_depth: 5,
    comments_newest_first: false,
    categories: [],
    tags: [],
    archives: [],
    comments: [],
    navigations: {},
    menu: [],
};

/**
 * A block's component. It may return a React element, or a string of HTML for
 * the common case of adjusting the saved HTML, which React can't output as is.
 */
export type BlockComponent = (props: BlockProps) => ReactNode | string;

const components = new Map<string, BlockComponent>();

/** Registers the component for a block type, such as `core/latest-posts`, replacing any before it. */
export function register(name: string, component: BlockComponent) {
    components.set(name, component);
}

export interface Rendered {
    html: string;
    /** Dynamic blocks with no component, such as `block core/latest-posts`. */
    unrendered: Set<string>;
    /** CSS the blocks' layouts need, for the page's head. */
    css: string;
}

export function render(
    content: string,
    page: Partial<Pick<BlockContext, 'data' | 'entry' | 'ancestors' | 'pageOf' | 'paginated'>> = {},
): Rendered {
    const unrendered = new Set<string>();
    const styles: Styles = new Map();
    const context: BlockContext = {
        data: page.data ?? emptyData,
        entry: page.entry ?? null,
        ancestors: page.ancestors ?? [],
        query: null,
        pagination: null,
        pageOf: page.pageOf ?? {},
        paginated: page.paginated ?? new Map(),
        ids: { next: 1 },
        comment: null,
    };
    const html = parse(content)
        .map((block) => renderBlock(block, { unrendered, styles }, context))
        .join('');
    return { html, unrendered, css: stylesheet(styles) };
}

interface Collected {
    unrendered: Set<string>;
    styles: Styles;
}

function renderBlock(block: Block, collected: Collected, context: BlockContext): string {
    const inside = block.blockName ? { ...context, ancestors: [...context.ancestors, block.blockName] } : context;
    const renderInner = (overrides: Partial<BlockContext> = {}) => {
        const inner = block.innerBlocks.map((child) => renderBlock(child, collected, { ...inside, ...overrides }));
        let next = 0;
        return { html: block.innerContent.map((piece) => piece ?? inner[next++]).join(''), inner: inner.join('') };
    };
    if (block.blockName === null) {
        return renderInner().html;
    }

    // Block supports, such as layout, apply after the block's component, as WordPress's render_block filter does.
    const component = components.get(block.blockName);
    if (!component) {
        if (block.innerContent.length === 0) {
            collected.unrendered.add(`block ${block.blockName}`);
        }
        return applyLayout(renderInner().html, block, collected.styles);
    }
    // Inner blocks render only if the component asks for them, since a Query Loop
    // renders them with its own context instead.
    let once: { html: string; inner: string } | undefined;
    const inner = () => (once ??= renderInner());
    const output = component({
        block,
        attrs: block.attrs ?? {},
        get html() {
            return inner().html;
        },
        get innerBlocks() {
            return inner().inner;
        },
        context,
        renderContent: (content) =>
            parse(content)
                .map((child) => renderBlock(child, collected, inside))
                .join(''),
        renderInner: (overrides) => renderInner(overrides).html,
    });
    const rendered = typeof output === 'string' ? output : isValidElement(output) ? renderToStaticMarkup(output) : '';
    return applyLayout(rendered, block, collected.styles);
}
