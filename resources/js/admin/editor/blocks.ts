/**
 * Converts stored content, in WordPress's block format, to the editor's document
 * and back.
 *
 * A block becomes editable only when writing it back gives exactly the text it
 * was read from, so opening and saving a page never changes a block nobody
 * edited. Any other block, and any block type the editor doesn't know, becomes a
 * locked block that keeps its markup as it was. Edited blocks are written the way
 * WordPress's block editor writes them, so WordPress would read them as valid.
 */

import type { Editor, JSONContent } from '@tiptap/core';
import { DOMParser, DOMSerializer, type Node, type Schema } from '@tiptap/pm/model';
import { type Attributes, type Block, parse, sources } from '../../site/blocks/parse';

/** What the editor keeps about a block it read: its type, attributes and wrapper. */
export interface Wp {
    name: string;
    attrs: Attributes;
    /** The wrapper's opening tag as it was read, such as `<p class="has-text-align-right">`. */
    open?: string;
    /** A quote's citation, as HTML. */
    citation?: string;
    /** A list's or quote's text around its inner blocks: before the first, between each, and after the last. */
    gaps?: string[];
    /** Text between this block and the one before it, such as `\n\n`. */
    before?: string;
    /** Text after the last block. */
    after?: string;
    /** An image's link, as its opening tag, such as `<a href="...">`. */
    link?: string;
    /** An image's caption's opening tag, such as `<figcaption class="wp-element-caption">`. */
    captionOpen?: string;
    /** An image's own classes besides `wp-image-12`, and its style, title and role, as read. */
    img?: { classes: string[]; style: string | null; title: string | null; role: string | null };
}

/** The block types the editor edits, by WordPress name. */
export const EDITABLE = [
    'core/paragraph',
    'core/heading',
    'core/list',
    'core/list-item',
    'core/quote',
    'core/separator',
    'core/code',
    'core/image',
];

/** Opens content in the editor. Opening isn't an edit, so undo can't take it back to empty. */
export function load(editor: Editor, content: string): void {
    editor
        .chain()
        .setMeta('addToHistory', false)
        .setContent(toDocument(content, editor.schema), { emitUpdate: false })
        .run();
}

/** Content as the editor's document. */
export function toDocument(content: string, schema: Schema): JSONContent {
    const nodes: JSONContent[] = [];
    let before = '';
    for (const block of parse(content)) {
        const source = sources.get(block) ?? '';
        if (block.blockName === null && source.trim() === '') {
            before += source;
            continue;
        }
        const node = block.blockName === null ? null : editable(block, schema);
        const wp = { ...(node?.attrs?.wp as Wp | undefined), before };
        nodes.push(
            node
                ? { ...node, attrs: { ...node.attrs, wp } }
                : {
                      type: 'wpLocked',
                      attrs: { name: block.blockName, markup: source, wp: { name: '', attrs: {}, before } },
                  },
        );
        before = '';
    }
    const last = nodes[nodes.length - 1];
    if (last && before) {
        (last.attrs!.wp as Wp).after = before;
    }
    return { type: 'doc', content: nodes.length > 0 ? nodes : [{ type: 'paragraph' }] };
}

/** The editor's document as stored content. */
export function toContent(doc: Node): string {
    let content = '';
    let after = '';
    doc.forEach((node) => {
        if (node.type.name === 'paragraph' && node.childCount === 0 && !node.attrs.wp) {
            return;
        }
        // An image block nobody picked an image for.
        if (node.type.name === 'wpImage' && !node.attrs.url) {
            return;
        }
        const wp = node.attrs.wp as Wp | null;
        content += (wp?.before ?? (content ? '\n\n' : '')) + save(node);
        after = wp?.after ?? after;
    });
    return content + after;
}

/** A block as WordPress's editor writes it. */
export function save(node: Node): string {
    const wp = (node.attrs.wp as Wp | null) ?? null;
    const attrs: Attributes = { ...wp?.attrs };
    switch (node.type.name) {
        case 'wpLocked':
            return node.attrs.markup as string;
        case 'paragraph':
            return comment('core/paragraph', attrs, `${opening(wp, 'p', '<p>')}${inline(node)}</p>`);
        case 'heading': {
            const level = node.attrs.level as number;
            if (level === 2) {
                delete attrs.level;
            } else {
                attrs.level = level;
            }
            const tag = `h${level}`;
            const html = `${opening(wp, tag, `<${tag} class="wp-block-heading">`)}${inline(node)}</${tag}>`;
            return comment('core/heading', attrs, html);
        }
        case 'bulletList':
        case 'orderedList': {
            const ordered = node.type.name === 'orderedList';
            if (ordered) {
                attrs.ordered = true;
            } else {
                delete attrs.ordered;
            }
            const tag = ordered ? 'ol' : 'ul';
            const items: string[] = [];
            node.forEach((item) => items.push(save(item)));
            const html = `${opening(wp, tag, `<${tag} class="wp-block-list">`)}${around(wp, items)}</${tag}>`;
            return comment('core/list', attrs, html);
        }
        case 'listItem': {
            const text: string[] = [];
            const lists: string[] = [];
            node.forEach((child) => {
                if (child.type.name === 'paragraph') {
                    text.push(inline(child));
                } else {
                    lists.push(save(child));
                }
            });
            return comment(
                'core/list-item',
                attrs,
                `${opening(wp, 'li', '<li>')}${text.join('<br>')}${lists.join('')}</li>`,
            );
        }
        case 'blockquote': {
            const inner: string[] = [];
            node.forEach((child) => inner.push(save(child)));
            const html = `${opening(wp, 'blockquote', '<blockquote class="wp-block-quote">')}${around(wp, inner)}${wp?.citation ?? ''}</blockquote>`;
            return comment('core/quote', attrs, html);
        }
        case 'horizontalRule':
            return comment(
                'core/separator',
                attrs,
                wp?.open ?? '<hr class="wp-block-separator has-alpha-channel-opacity"/>',
            );
        case 'wpImage':
            return comment('core/image', imageAttrs(node, attrs), imageHtml(node, wp));
        case 'codeBlock': {
            const code = escape(node.textContent);
            return comment(
                'core/code',
                attrs,
                `${opening(wp, 'pre', '<pre class="wp-block-code">')}<code>${code}</code></pre>`,
            );
        }
        default:
            throw new Error(`The editor can't save a ${node.type.name} node.`);
    }
}

/** A block read into the editor, or null when writing it back wouldn't give its exact text. */
function editable(block: Block, schema: Schema): JSONContent | null {
    const node = read(block, schema);
    if (!node) {
        return null;
    }
    try {
        return save(schema.nodeFromJSON(node)) === sources.get(block) ? node : null;
    } catch {
        return null;
    }
}

function read(block: Block, schema: Schema): JSONContent | null {
    if (!block.blockName || !EDITABLE.includes(block.blockName) || block.attrs === null) {
        return null;
    }
    const wp: Wp = { name: block.blockName, attrs: block.attrs };
    const first = (block.innerContent[0] ?? '').replace(/^\n/, '');
    const children = (): JSONContent[] | null => {
        const nodes = block.innerBlocks.map((inner) => read(inner, schema));
        return nodes.every((n) => n !== null) ? (nodes as JSONContent[]) : null;
    };
    switch (block.blockName) {
        case 'core/paragraph':
        case 'core/heading': {
            const tag = block.blockName === 'core/paragraph' ? 'p' : `h${Number(block.attrs.level ?? 2)}`;
            const element = only(block.innerHTML, tag);
            if (!element || block.innerBlocks.length > 0) {
                return null;
            }
            wp.open = tagOf(block.innerHTML.trim());
            const type = block.blockName === 'core/paragraph' ? 'paragraph' : 'heading';
            const parsed = DOMParser.fromSchema(schema).parse(element, { topNode: schema.nodes[type].create() });
            const attrs = type === 'heading' ? { level: Number(block.attrs.level ?? 2), wp } : { wp };
            return { type, attrs, content: parsed.content.toJSON() as JSONContent[] };
        }
        case 'core/list': {
            const tag = block.attrs.ordered === true ? 'ol' : 'ul';
            const g = gaps(block);
            wp.open = tagOf(g[0]);
            const end = new RegExp(`</${tag}>\\n?$`);
            if (!wp.open || !end.test(g[g.length - 1])) {
                return null;
            }
            wp.gaps = [g[0].slice(wp.open.length), ...g.slice(1, -1), g[g.length - 1].replace(end, '')];
            const items = children();
            if (!wp.open?.startsWith(`<${tag}`) || !items) {
                return null;
            }
            return { type: tag === 'ol' ? 'orderedList' : 'bulletList', attrs: { wp }, content: items };
        }
        case 'core/list-item': {
            wp.open = tagOf(first);
            // Without a nested list, the item's text ends with its closing tag.
            const text = first.slice(wp.open?.length ?? 0).replace(/<\/li>\n?$/, '');
            const element = only(`${wp.open ?? ''}${text}</li>`, 'li');
            const lists = children();
            if (!wp.open || !element || !lists) {
                return null;
            }
            const paragraph = DOMParser.fromSchema(schema).parse(element, { topNode: schema.nodes.paragraph.create() });
            return { type: 'listItem', attrs: { wp }, content: [paragraph.toJSON() as JSONContent, ...lists] };
        }
        case 'core/quote': {
            const g = gaps(block);
            wp.open = tagOf(g[0]);
            const end = /^([\s\S]*?)(<cite>[\s\S]*<\/cite>)?<\/blockquote>\n?$/.exec(g[g.length - 1]);
            if (!wp.open || !end) {
                return null;
            }
            wp.citation = end[2] ?? '';
            wp.gaps = [g[0].slice(wp.open.length), ...g.slice(1, -1), end[1]];
            const inner = children();
            if (!wp.open?.startsWith('<blockquote') || !inner || inner.length === 0) {
                return null;
            }
            return { type: 'blockquote', attrs: { wp }, content: inner };
        }
        case 'core/separator':
            wp.open = block.innerHTML.trim();
            return wp.open.startsWith('<hr') ? { type: 'horizontalRule', attrs: { wp } } : null;
        case 'core/image': {
            const html = block.innerHTML.trim();
            const found =
                /^(<figure\b[^>]*>)(?:(<a\b[^>]*>)(<img\b[^>]*>)<\/a>|(<img\b[^>]*>))(?:(<figcaption\b[^>]*>)([\s\S]*?)<\/figcaption>)?<\/figure>$/.exec(
                    html,
                );
            const img = found && only(found[3] ?? found[4], 'img');
            if (!found || !img || block.innerBlocks.length > 0) {
                return null;
            }
            const classes = (img.getAttribute('class') ?? '').split(/\s+/).filter(Boolean);
            const id = Number(/^wp-image-(\d+)$/.exec(classes.find((c) => /^wp-image-\d+$/.test(c)) ?? '')?.[1] ?? 0);
            wp.open = found[1];
            wp.link = found[2];
            wp.captionOpen = found[5];
            wp.img = {
                classes: classes.filter((c) => !/^wp-image-\d+$/.test(c)),
                style: img.getAttribute('style'),
                title: img.getAttribute('title'),
                role: img.getAttribute('role'),
            };
            const figcaption = found[5] ? only(`${found[5]}${found[6]}</figcaption>`, 'figcaption') : null;
            const caption = figcaption
                ? (DOMParser.fromSchema(schema)
                      .parse(figcaption, { topNode: schema.nodes.wpImage.create() })
                      .content.toJSON() as JSONContent[] | null)
                : null;
            const attrs = {
                id: id || null,
                url: img.getAttribute('src') ?? '',
                alt: img.getAttribute('alt') ?? '',
                href: found[2] ? (only(`${found[2]}</a>`, 'a')?.getAttribute('href') ?? null) : null,
                sizeSlug: typeof block.attrs.sizeSlug === 'string' ? block.attrs.sizeSlug : null,
                wp,
            };
            return { type: 'wpImage', attrs, content: caption ?? [] };
        }
        case 'core/code': {
            const element = only(block.innerHTML, 'pre');
            const code = element?.firstElementChild;
            if (!element || element.childNodes.length !== 1 || code?.tagName !== 'CODE') {
                return null;
            }
            wp.open = tagOf(block.innerHTML.trim());
            const text = code.textContent ?? '';
            return { type: 'codeBlock', attrs: { wp }, content: text ? [{ type: 'text', text }] : [] };
        }
    }
    return null;
}

/**
 * The saved text around a block's inner blocks: before the first, between each,
 * and after the last, without the newline after the opening delimiter.
 */
function gaps(block: Block): string[] {
    const found = [''];
    for (const piece of block.innerContent) {
        if (piece === null) {
            found.push('');
        } else {
            found[found.length - 1] += piece;
        }
    }
    found[0] = found[0].replace(/^\n/, '');
    return found;
}

/** Inner blocks with the text that was around them, and WordPress's blank line between new ones. */
function around(wp: Wp | null, inner: string[]): string {
    const g = wp?.gaps ?? [];
    const between = inner.map((html, i) => (i === 0 ? '' : (g[i] ?? '\n\n')) + html).join('');
    const after = g.length > 1 ? g[g.length - 1] : '';
    return (g[0] ?? '') + between + after;
}

/** The single element `html` holds, if it's a `tag`. */
function only(html: string, tag: string): Element | null {
    const template = document.createElement('template');
    template.innerHTML = html.trim();
    const element = template.content.firstElementChild;
    return template.content.childNodes.length === 1 && element?.tagName.toLowerCase() === tag ? element : null;
}

function tagOf(html: string): string | undefined {
    return /^<[a-z][a-z0-9]*\b[^>]*>/i.exec(html)?.[0];
}

/** The wrapper's opening tag as it was read, unless the block has become another tag. */
function opening(wp: Wp | null, tag: string, fallback: string): string {
    return wp?.open && new RegExp(`^<${tag}[\\s>/]`).test(wp.open) ? wp.open : fallback;
}

function inline(node: Node): string {
    const container = document.createElement('div');
    container.appendChild(DOMSerializer.fromSchema(node.type.schema).serializeFragment(node.content, { document }));
    return container.innerHTML;
}

/** An image block's comment attributes: what was read, with its ID and size as they are now. */
function imageAttrs(node: Node, attrs: Attributes): Attributes {
    const id = node.attrs.id as number | null;
    const size = node.attrs.sizeSlug as string | null;
    // A new block's attributes, in the order WordPress's editor writes them.
    const fresh = !(node.attrs.wp as Wp | null)?.open;
    if (id) {
        attrs.id = id;
    } else {
        delete attrs.id;
    }
    if (size) {
        attrs.sizeSlug = size;
    } else {
        delete attrs.sizeSlug;
    }
    if (fresh) {
        attrs.linkDestination = 'none';
    }
    return attrs;
}

/** An image block's HTML as WordPress's image block saves it. */
function imageHtml(node: Node, wp: Wp | null): string {
    const { id, url, alt, sizeSlug } = node.attrs as {
        id: number | null;
        url: string;
        alt: string;
        sizeSlug: string | null;
    };
    const caption = node.childCount > 0 ? inline(node) : '';
    const size = sizeSlug ? `size-${sizeSlug}` : '';
    let open = wp?.open ?? `<figure class="wp-block-image${size ? ` ${size}` : ''}">`;
    if (wp?.open) {
        // Swap its size class, keeping the rest of the wrapper as it was read.
        open = / size-[\w-]+/.test(open)
            ? open.replace(/ size-[\w-]+/, size ? ` ${size}` : '')
            : size
              ? open.replace(/class="([^"]*)"/, `class="$1 ${size}"`)
              : open;
    }
    const extra = wp?.img ?? { classes: [], style: null, title: null, role: null };
    const classes = [...extra.classes, ...(id ? [`wp-image-${id}`] : [])].join(' ');
    const attribute = (name: string, value: string | null) => (value === null ? '' : ` ${name}="${quote(value)}"`);
    const img = `<img src="${quote(url)}" alt="${quote(alt)}"${attribute('class', classes || null)}${attribute('style', extra.style)}${attribute('title', extra.title)}${attribute('role', extra.role)}/>`;
    const href = node.attrs.href as string | null;
    const link = wp?.link && href !== null ? wp.link.replace(/href="[^"]*"/, `href="${quote(href)}"`) : wp?.link;
    const figcaption = caption
        ? `${wp?.captionOpen ?? '<figcaption class="wp-element-caption">'}${caption}</figcaption>`
        : '';
    return `${open}${link ? `${link}${img}</a>` : img}${figcaption}</figure>`;
}

/** An attribute value as WordPress's `escapeAttribute` writes it. */
function quote(value: string): string {
    return value
        .replace(/&(?!([a-z0-9]+|#[0-9]+|#x[a-f0-9]+);)/gi, '&amp;')
        .replace(/"/g, '&quot;')
        .replace(/>/g, '&gt;');
}

function escape(text: string): string {
    return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

/** WordPress's block delimiters around `html`, with the attributes as its serializer writes them. */
function comment(name: string, attrs: Attributes, html: string): string {
    const short = name.startsWith('core/') ? name.slice(5) : name;
    const json =
        Object.keys(attrs).length === 0
            ? ''
            : `${JSON.stringify(attrs)
                  .replace(/--/g, '\\u002d\\u002d')
                  .replace(/</g, '\\u003c')
                  .replace(/>/g, '\\u003e')
                  .replace(/&/g, '\\u0026')
                  .replace(/\\"/g, '\\u0022')} `;
    return `<!-- wp:${short} ${json}-->\n${html}\n<!-- /wp:${short} -->`;
}
