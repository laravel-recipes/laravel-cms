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
import { isValidElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { Attributes, Block } from './parse';
import { parse } from './parse';

export interface BlockProps {
    block: Block;
    attrs: Attributes;
    /** The block's saved HTML with its inner blocks rendered in place: what it renders without a component. */
    html: string;
    /** Only the inner blocks, rendered. */
    innerBlocks: string;
}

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
}

export function render(content: string): Rendered {
    const unrendered = new Set<string>();
    const html = parse(content)
        .map((block) => renderBlock(block, unrendered))
        .join('');
    return { html, unrendered };
}

function renderBlock(block: Block, unrendered: Set<string>): string {
    const inner = block.innerBlocks.map((child) => renderBlock(child, unrendered));
    let next = 0;
    const html = block.innerContent.map((piece) => piece ?? inner[next++]).join('');
    if (block.blockName === null) {
        return html;
    }

    const component = components.get(block.blockName);
    if (!component) {
        if (block.innerContent.length === 0) {
            unrendered.add(`block ${block.blockName}`);
        }
        return html;
    }
    const output = component({ block, attrs: block.attrs ?? {}, html, innerBlocks: inner.join('') });
    if (typeof output === 'string') {
        return output;
    }
    return isValidElement(output) ? renderToStaticMarkup(output) : '';
}
