/**
 * WordPress's layout block support: the classes it adds to blocks with flow,
 * constrained, flex, and grid layouts, and the CSS each layout needs, following
 * `wp_render_layout_support_flag` in WordPress 7.2.
 *
 * WordPress names each layout's CSS class with a hash of the layout and the
 * theme's gap settings. The CMS has no theme, so it hashes the block's own
 * default gap where WordPress would use the theme's, and class names match
 * WordPress's on a site whose theme sets no block gap. Viewport-specific
 * layouts and child layouts (`style.layout` on a block in a flex or grid) aren't
 * ported yet.
 */

import { createHash } from 'node:crypto';
import type { Attributes, Block } from './parse';

type Layout = Record<string, unknown>;

/** A block's layout support: its default layout, and the gap it uses when none is set. */
export interface LayoutSupport {
    default?: Layout;
    gap?: string;
}

/** Core blocks with layout support, from their block.json. Plugins add their blocks here. */
export const layoutSupport = new Map<string, LayoutSupport>([
    ['core/accordion', {}],
    ['core/accordion-item', {}],
    ['core/accordion-panel', {}],
    ['core/buttons', { default: { type: 'flex' } }],
    ['core/column', {}],
    ['core/columns', { default: { type: 'flex', flexWrap: 'nowrap' }, gap: '2em' }],
    ['core/comments-pagination', { default: { type: 'flex' } }],
    ['core/cover', {}],
    ['core/details', {}],
    ['core/gallery', { default: { type: 'flex' } }],
    ['core/group', {}],
    ['core/latest-posts', { gap: '1.25em' }],
    ['core/navigation', { default: { type: 'flex' } }],
    ['core/post-content', {}],
    ['core/post-template', { gap: '1.25em' }],
    ['core/query', {}],
    ['core/query-pagination', { default: { type: 'flex' } }],
    ['core/quote', {}],
    ['core/social-links', { default: { type: 'flex' } }],
    ['core/tab-list', { default: { type: 'flex', flexWrap: 'wrap' } }],
    ['core/tab-panel', {}],
    ['core/tabs', {}],
    ['core/term-template', { gap: '1.25em' }],
    ['core/terms-query', {}],
]);

/** CSS rules collected while a page renders: declarations by selector, merged as WordPress's style engine does. */
export type Styles = Map<string, Map<string, string>>;

export function stylesheet(styles: Styles): string {
    return [...styles]
        .map(([selector, declarations]) => {
            const body = [...declarations].map(([property, value]) => `${property}:${value};`).join('');
            return `${selector}{${body}}`;
        })
        .join('');
}

const layoutClasses: Record<string, string> = {
    default: 'is-layout-flow',
    constrained: 'is-layout-constrained',
    flex: 'is-layout-flex',
    grid: 'is-layout-grid',
};

/** Adds the classes a block's layout needs, and collects its CSS in `styles`. */
export function applyLayout(html: string, block: Block, styles: Styles): string {
    const name = block.blockName;
    const support = name ? layoutSupport.get(name) : undefined;
    if (!name || !support || !/<[a-zA-Z]/.test(html)) {
        return html;
    }
    const attrs: Attributes = block.attrs ?? {};
    const attrLayout = (attrs.layout ?? undefined) as Layout | undefined;
    const used: Layout = { ...(attrLayout ?? support.default) };
    if (used.inherit || used.contentSize) {
        used.type = 'constrained';
    }

    const classes: string[] = [];
    for (const [key, prefix] of [
        ['orientation', 'is-'],
        ['justifyContent', 'is-content-justification-'],
    ] as const) {
        const value = attrLayout?.[key];
        if (typeof value === 'string' && value !== '') {
            classes.push(prefix + sanitizeTitle(value));
        }
    }
    if (attrLayout?.flexWrap === 'nowrap') {
        classes.push('is-nowrap');
    }
    const layoutClass =
        typeof used.type === 'string' ? (layoutClasses[used.type] ?? '') : (layoutClasses.default ?? '');
    if (layoutClass) {
        classes.push(layoutClass);
    }

    const style = (attrs.style ?? {}) as { spacing?: Record<string, unknown> };
    const gap = sanitizeGap(style.spacing?.blockGap);
    const fallbackGap = (sanitizeGap(support.gap) as string | null) ?? '0.5em';
    const spacing = style.spacing ?? null;
    // WordPress also hashes whether the theme supports block gap, and whether the block skips serializing it.
    const hash = md5(phpJson([used, true, gap, false, fallbackGap, spacing])).slice(0, 8);
    const container = `wp-container-${sanitizeTitle(name)}-is-layout-${hash}`;
    const rules = layoutRules(`.${container}`, used, gap, fallbackGap, spacing);
    if (rules.length > 0) {
        classes.push(container);
        for (const [selector, declarations] of rules) {
            const merged = styles.get(selector) ?? new Map<string, string>();
            for (const [property, value] of Object.entries(declarations)) {
                merged.set(property, value);
            }
            styles.set(selector, merged);
        }
    }

    const [namespace, ...rest] = name.split('/');
    classes.push(`wp-block-${namespace === 'core' ? rest.join('/') : [namespace, ...rest].join('-')}-${layoutClass}`);

    return addClassesToWrapper(html, block, classes);
}

type Rule = [string, Record<string, string>];

/** The CSS `wp_get_layout_style` generates for a layout. */
function layoutRules(
    selector: string,
    layout: Layout,
    gap: unknown,
    fallbackGap: string,
    spacing: Record<string, unknown> | null,
): Rule[] {
    const rules: Rule[] = [];
    const type = typeof layout.type === 'string' ? layout.type : 'default';
    const string = (key: string) => (typeof layout[key] === 'string' ? (layout[key] as string) : '');

    if (type === 'default' || type === 'constrained') {
        if (type === 'constrained') {
            const content = string('contentSize');
            const wide = string('wideSize');
            const justify = string('justifyContent') || 'center';
            const children = `${selector} > :where(:not(.alignleft):not(.alignright):not(.alignfull))`;
            if (content || wide) {
                rules.push(
                    [
                        children,
                        {
                            'max-width': (content || wide).split(';')[0],
                            'margin-left': justify === 'left' ? '0 !important' : 'auto !important',
                            'margin-right': justify === 'right' ? '0 !important' : 'auto !important',
                        },
                    ],
                    [`${selector} > .alignwide`, { 'max-width': (wide || content).split(';')[0] }],
                    [`${selector} .alignfull`, { 'max-width': 'none' }],
                );
            }
            // Full-width children reach the edges of a block with horizontal padding.
            const padding = spacing?.padding;
            if (padding && typeof padding === 'object') {
                for (const side of ['right', 'left'] as const) {
                    let value = (padding as Record<string, unknown>)[side];
                    if (typeof value === 'string' && value !== '') {
                        value = value === '0' ? '0px' : preset(value);
                        rules.push([
                            `${selector} > .alignfull`,
                            { [`margin-${side}`]: `calc(${value as string} * -1)` },
                        ]);
                    }
                }
            }
            if (justify === 'left' || justify === 'right') {
                rules.push([children, { [`margin-${justify}`]: '0 !important' }]);
            }
        }
        const blockGap = gap !== null && typeof gap === 'object' ? ((gap as Record<string, string>).top ?? null) : gap;
        if (typeof blockGap === 'string') {
            rules.push(
                [`${selector} > *`, { 'margin-block-start': '0', 'margin-block-end': '0' }],
                [`${selector} > * + *`, { 'margin-block-start': preset(blockGap), 'margin-block-end': '0' }],
            );
        }
    } else if (type === 'flex') {
        const horizontal = (layout.orientation ?? 'horizontal') === 'horizontal';
        const justifyOptions: Record<string, string> = {
            left: 'flex-start',
            right: 'flex-end',
            center: 'center',
            ...(horizontal ? { 'space-between': 'space-between' } : { stretch: 'stretch' }),
        };
        const alignOptions: Record<string, string> = {
            top: 'flex-start',
            center: 'center',
            bottom: 'flex-end',
            ...(horizontal ? { stretch: 'stretch' } : { 'space-between': 'space-between' }),
        };
        if (layout.flexWrap === 'nowrap') {
            rules.push([selector, { 'flex-wrap': 'nowrap' }]);
        }
        if (gap !== null) {
            const combined = combineGap(gap, fallbackGap).value;
            if (combined !== '') {
                rules.push([selector, { gap: combined }]);
            }
        }
        const justify = justifyOptions[string('justifyContent')];
        const align = alignOptions[string('verticalAlignment')];
        if (horizontal) {
            if (justify) {
                rules.push([selector, { 'justify-content': justify }]);
            }
            if (align) {
                rules.push([selector, { 'align-items': align }]);
            }
        } else {
            rules.push(
                [selector, { 'flex-direction': 'column' }],
                [selector, { 'align-items': justify ?? 'flex-start' }],
            );
            if (align) {
                rules.push([selector, { 'justify-content': align }]);
            }
        }
    } else if (type === 'grid') {
        const count = toInt(layout.columnCount);
        const rows = toInt(layout.rowCount);
        let responsiveGap = fallbackGap;
        let gapValue: string | null = null;
        if (gap !== null) {
            const combined = combineGap(gap, fallbackGap);
            gapValue = combined.value;
            responsiveGap = combined.responsive;
        }
        if (responsiveGap === '0') {
            responsiveGap = '0px';
        }
        const auto = layout.autoFit ? 'auto-fit' : 'auto-fill';
        const minimum = string('minimumColumnWidth');
        const grid: Record<string, string> = {};
        if (count && minimum) {
            const max = `max(min(${minimum}, 100%), (100% - (${responsiveGap} * (${count} - 1))) /${count})`;
            grid['grid-template-columns'] = `repeat(${auto}, minmax(${max}, 1fr))`;
        } else if (count) {
            grid['grid-template-columns'] = `repeat(${count}, minmax(0, 1fr))`;
        } else {
            grid['grid-template-columns'] = `repeat(${auto}, minmax(min(${minimum || '12rem'}, 100%), 1fr))`;
        }
        if (!count || minimum) {
            grid['container-type'] = 'inline-size';
        }
        rules.push([selector, grid]);
        if (count && rows) {
            rules.push([selector, { 'grid-template-rows': `repeat(${rows}, minmax(1rem, auto))` }]);
        }
        if (gapValue !== null) {
            rules.push([selector, { gap: gapValue }]);
        }
    }
    return rules;
}

/** A gap as CSS: one value, or the top and left gaps for a gap set per side. */
function combineGap(gap: unknown, fallback: string): { value: string; responsive: string } {
    if (gap === null || typeof gap !== 'object') {
        const value = preset(String(gap));
        return { value, responsive: value };
    }
    const sides = gap as Record<string, string>;
    const top = preset(sides.top ?? fallback);
    const left = preset(sides.left ?? fallback);
    return { value: `${top} ${left}`, responsive: left };
}

/** Turns a spacing preset such as `var:preset|spacing|40` into its CSS variable. */
function preset(value: string): string {
    if (!value.includes('var:preset|spacing|')) {
        return value;
    }
    const slug = value
        .slice(value.lastIndexOf('|') + 1)
        .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
        .replace(/[\s_]+/g, '-')
        .toLowerCase();
    return `var(--wp--preset--spacing--${slug})`;
}

/** `wp_sanitize_block_gap_value`: drops gaps that could break out of a CSS declaration. */
function sanitizeGap(value: unknown): unknown {
    if (value !== null && typeof value === 'object') {
        const kept = Object.entries(value).flatMap(([key, side]) => {
            const clean = sanitizeGap(side);
            return typeof clean === 'string' ? [[key, clean] as const] : [];
        });
        return kept.length > 0 ? Object.fromEntries(kept) : null;
    }
    if (value === 0) {
        return '0';
    }
    if (typeof value !== 'string' || value.trim() === '') {
        return null;
    }
    if (/^var\(--[a-zA-Z0-9_-]+\)$/.test(value)) {
        return value;
    }
    return /[\\(&=}]|\/\*/.test(value) ? null : value;
}

function toInt(value: unknown): number | null {
    if (typeof value === 'number') {
        return Math.trunc(value);
    }
    return typeof value === 'string' && value.trim() !== '' && !Number.isNaN(Number(value))
        ? Math.trunc(Number(value))
        : null;
}

function sanitizeTitle(value: string): string {
    return value
        .toLowerCase()
        .replace(/[^a-z0-9_-]+/g, '-')
        .replace(/-+/g, '-')
        .replace(/^-|-$/g, '');
}

function md5(value: string): string {
    return createHash('md5').update(value).digest('hex');
}

/**
 * JSON encoded as PHP's `wp_json_encode` encodes the same parsed block
 * attributes, so hashes match WordPress's: slashes and non-ASCII characters
 * escaped, and empty objects as `[]`, since PHP decodes them to empty arrays.
 */
function phpJson(value: unknown): string {
    if (value === null || value === undefined) {
        return 'null';
    }
    if (typeof value === 'string') {
        return JSON.stringify(value)
            .replace(/\//g, '\\/')
            .replace(/[\u0080-\uffff]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`);
    }
    if (typeof value !== 'object') {
        return JSON.stringify(value);
    }
    if (Array.isArray(value)) {
        return `[${value.map(phpJson).join(',')}]`;
    }
    const entries = Object.entries(value);
    if (entries.length === 0) {
        return '[]';
    }
    return `{${entries.map(([key, item]) => `${phpJson(key)}:${phpJson(item)}`).join(',')}}`;
}

const VOID = new Set([
    'area',
    'base',
    'br',
    'col',
    'embed',
    'hr',
    'img',
    'input',
    'link',
    'meta',
    'source',
    'track',
    'wbr',
]);
const TAG = /<(\/?)([a-zA-Z][a-zA-Z0-9-]*)((?:[^>"']|"[^"]*"|'[^']*')*)>/g;

function classOf(attributes: string): string | null {
    const match = /\sclass\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i.exec(attributes);
    return match ? (match[1] ?? match[2] ?? match[3] ?? '') : null;
}

/**
 * Adds classes where WordPress does: to the element that wraps the inner
 * blocks, such as a cover's inner container, or else the first element.
 */
function addClassesToWrapper(html: string, block: Block, classes: string[]): string {
    let wrapper: string | null = null;
    const first = block.innerContent[0];
    if (typeof first === 'string' && block.innerContent.length > 1) {
        const open: (string | null)[] = [];
        for (const [, closing, tag, attributes] of first.matchAll(TAG)) {
            if (closing) {
                open.pop();
            } else if (!VOID.has(tag.toLowerCase())) {
                open.push(classOf(attributes));
            }
        }
        wrapper = open.reverse().find((value) => value) ?? null;
    }

    for (const match of html.matchAll(TAG)) {
        const [whole, closing, tag, attributes] = match;
        if (closing) {
            continue;
        }
        const existing = classOf(attributes);
        if (wrapper && !(existing ?? '').includes(wrapper)) {
            continue;
        }
        const have = (existing ?? '').split(/\s+/).filter(Boolean);
        const merged = [...have, ...classes.filter((c) => !have.includes(c))].join(' ');
        const replaced =
            existing === null
                ? `<${tag} class="${merged}"${attributes}>`
                : `<${tag}${attributes.replace(/\sclass\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/i, ` class="${merged}"`)}>`;
        return html.slice(0, match.index) + replaced + html.slice(match.index + whole.length);
    }
    return html;
}
