/**
 * Components for core blocks whose saved HTML WordPress changes when it renders
 * them. Static blocks WordPress leaves alone need none.
 */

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
