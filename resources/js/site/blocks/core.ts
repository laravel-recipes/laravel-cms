/**
 * Components for core blocks whose saved HTML WordPress changes when it renders
 * them. Static blocks WordPress leaves alone need none.
 */

import type { Attributes } from './parse';
import { register } from './render';

/** Adds classes to the first `tag` element in `html`, the way WordPress's block supports do. */
export function addClasses(html: string, tag: string, classes: string[]): string {
    const opening = new RegExp(`<(${tag})(?=[\\s>/])([^>]*)>`, 'i');
    return html.replace(opening, (whole, name: string, rest: string) => {
        const existing = /\sclass="([^"]*)"/.exec(rest);
        if (!existing) {
            return `<${name} class="${classes.join(' ')}"${rest}>`;
        }
        const have = existing[1].split(/\s+/).filter(Boolean);
        const missing = classes.filter((c) => !have.includes(c));
        if (missing.length === 0) {
            return whole;
        }
        const merged = [...have, ...missing].join(' ');
        return `<${name}${rest.replace(existing[0], ` class="${merged}"`)}>`;
    });
}

/** WordPress 7.2 adds `wp-block-paragraph` to every paragraph. */
register('core/paragraph', ({ html }) => addClasses(html, 'p', ['wp-block-paragraph']));

// Blocks saved before their class existed get it at render time.
register('core/heading', ({ html }) => addClasses(html, 'h[1-6]', ['wp-block-heading']));
register('core/list', ({ html }) => addClasses(html, '[ou]l', ['wp-block-list']));

/** The layout type WordPress gives a block whose layout defaults to flow. */
function layoutType(attrs: Attributes): string {
    const layout = (attrs.layout ?? {}) as { type?: string; inherit?: boolean };
    if (layout.type) {
        return layout.type === 'default' ? 'flow' : layout.type;
    }
    return layout.inherit ? 'constrained' : 'flow';
}

/**
 * Flow and constrained layouts only add classes. Flex layouts, and constrained
 * ones with a content size, also need CSS WordPress generates per block, which
 * isn't ported yet, so those keep their saved HTML.
 */
function layout(name: string, slug: string, element: string) {
    register(name, ({ attrs, html }) => {
        const type = layoutType(attrs);
        const layoutAttrs = (attrs.layout ?? {}) as Record<string, unknown>;
        if (type === 'flex' || layoutAttrs.contentSize || layoutAttrs.wideSize) {
            return html;
        }
        return addClasses(html, element, [`is-layout-${type}`, `wp-block-${slug}-is-layout-${type}`]);
    });
}

for (const name of [
    'group',
    'quote',
    'column',
    'details',
    'accordion',
    'accordion-item',
    'accordion-panel',
    'tab-panel',
]) {
    layout(`core/${name}`, name, '[a-z][a-z0-9]*');
}
// A cover's layout applies to its inner container, not the cover itself.
register('core/cover', ({ attrs, html }) => {
    const type = layoutType(attrs);
    if (type === 'flex') {
        return html;
    }
    return html.replace(
        /(<div class="wp-block-cover__inner-container)(")/,
        `$1 is-layout-${type} wp-block-cover-is-layout-${type}$2`,
    );
});
