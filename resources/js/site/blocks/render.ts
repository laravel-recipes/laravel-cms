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
import type { BlockData, CurrentEntry } from '../types';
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
}

/** What dynamic blocks read: the site's content, the page's entry, and the blocks this one is inside. */
export interface BlockContext {
    data: BlockData;
    entry: CurrentEntry | null;
    /** Names of the blocks this one is inside, outermost first. */
    ancestors: string[];
}

const emptyData: BlockData = {
    name: '',
    tagline: '',
    front_page_id: null,
    posts: [],
    pages: [],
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
    page: { data?: BlockData; entry?: CurrentEntry | null; ancestors?: string[] } = {},
): Rendered {
    const unrendered = new Set<string>();
    const styles: Styles = new Map();
    const context = { data: page.data ?? emptyData, entry: page.entry ?? null, ancestors: page.ancestors ?? [] };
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
    const inner = block.innerBlocks.map((child) => renderBlock(child, collected, inside));
    let next = 0;
    const html = block.innerContent.map((piece) => piece ?? inner[next++]).join('');
    if (block.blockName === null) {
        return html;
    }

    // Block supports, such as layout, apply after the block's component, as WordPress's render_block filter does.
    const component = components.get(block.blockName);
    if (!component) {
        if (block.innerContent.length === 0) {
            collected.unrendered.add(`block ${block.blockName}`);
        }
        return applyLayout(html, block, collected.styles);
    }
    const output = component({
        block,
        attrs: block.attrs ?? {},
        html,
        innerBlocks: inner.join(''),
        context,
        renderContent: (content) =>
            parse(content)
                .map((child) => renderBlock(child, collected, inside))
                .join(''),
    });
    const rendered = typeof output === 'string' ? output : isValidElement(output) ? renderToStaticMarkup(output) : '';
    return applyLayout(rendered, block, collected.styles);
}
