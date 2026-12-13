/**
 * The editor's content model: the block types it edits, WordPress's inline
 * formatting, and a locked node for every other block. Each node keeps what was
 * read about its block in a `wp` attribute, which `blocks.ts` writes back.
 */

import { Extension, type JSONContent, Mark, Node, mergeAttributes } from '@tiptap/core';
import type { Node as PmNode } from '@tiptap/pm/model';
import { type EditorState, NodeSelection, Selection, TextSelection } from '@tiptap/pm/state';
import StarterKit from '@tiptap/starter-kit';
import { type BlockColors, type Wp as WpBlock, withBlockColors } from './blocks';

/** The blocks whose wrapper takes WordPress's text and background color, by WordPress name. */
const COLORED = ['core/paragraph', 'core/heading', 'core/list', 'core/quote'];

/** Keeps each block's type, attributes and wrapper. A block split from it is a new block. */
const Wp = Extension.create({
    name: 'wp',
    addGlobalAttributes() {
        return [
            {
                types: [
                    'paragraph',
                    'heading',
                    'bulletList',
                    'orderedList',
                    'listItem',
                    'blockquote',
                    'horizontalRule',
                    'codeBlock',
                    'wpImage',
                    'wpLocked',
                ],
                attributes: {
                    wp: {
                        default: null,
                        keepOnSplit: false,
                        parseHTML: () => null,
                        // Paragraphs and headings show their wrapper's classes and style, such as their colors.
                        renderHTML: ({ wp }) => {
                            const block = wp as WpBlock | null;
                            if (!block?.open || !COLORED.includes(block.name)) return {};
                            const value = (name: string) =>
                                new RegExp(`\\s${name}="([^"]*)"`).exec(block.open ?? '')?.[1] ?? null;
                            return { class: value('class'), style: value('style') };
                        },
                    },
                },
            },
        ];
    },
});

/** A block the editor doesn't edit, kept exactly as it was. Its node view shows a preview. */
export const Locked = Node.create({
    name: 'wpLocked',
    group: 'block',
    atom: true,
    selectable: true,
    addAttributes() {
        return {
            name: { default: null, rendered: false },
            markup: { default: '', rendered: false },
        };
    },
    parseHTML() {
        return [{ tag: 'div[data-wp-locked]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes(HTMLAttributes, { 'data-wp-locked': '' })];
    },
});

/**
 * WordPress's image block: an image from the media library at one of its sizes,
 * with alternative text. Its content is its caption, edited in place with the
 * same formatting as a paragraph. Its node view edits the rest.
 */
export const Image = Node.create<{ entry: number; canUpload: boolean }>({
    name: 'wpImage',
    group: 'block',
    content: 'inline*',
    defining: true,
    isolating: true,
    selectable: true,
    addOptions() {
        return { entry: 0, canUpload: false };
    },
    addAttributes() {
        return {
            id: { default: null, rendered: false },
            url: { default: '', rendered: false },
            alt: { default: '', rendered: false },
            sizeSlug: { default: null, rendered: false },
            /** Where its link goes, when it has one: for a link to the media file, the full-size file. */
            href: { default: null, rendered: false },
        };
    },
    parseHTML() {
        return [{ tag: 'figure[data-wp-image]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['figure', mergeAttributes(HTMLAttributes, { 'data-wp-image': '' }), 0];
    },
    addKeyboardShortcuts() {
        const inCaption = () => this.editor.state.selection.$from.parent.type.name === this.name;
        return {
            // Enter ends the caption and starts a paragraph after the image, as in WordPress.
            Enter: () => {
                if (!inCaption()) return false;
                const after = this.editor.state.selection.$from.after();
                return this.editor
                    .chain()
                    .insertContentAt(after, { type: 'paragraph' })
                    .focus(after + 1)
                    .run();
            },
            // The caption's edges don't join it to the blocks around it.
            Backspace: () => {
                const { $from, empty } = this.editor.state.selection;
                return inCaption() && empty && $from.parentOffset === 0;
            },
            Delete: () => {
                const { $from, empty } = this.editor.state.selection;
                return inCaption() && empty && $from.parentOffset === $from.parent.content.size;
            },
        };
    },
});

/** WordPress's formats that are a bare tag, beyond those StarterKit brings. */
const formats = ['sub', 'sup', 'kbd'].map((tag) =>
    Mark.create({
        name: tag,
        parseHTML: () => [{ tag }],
        renderHTML: ({ HTMLAttributes }) => [tag, HTMLAttributes, 0],
    }),
);

/** The blocks the inserter adds, with the titles and search keywords WordPress gives them. */
export const insertable: { title: string; keywords: string[]; content: JSONContent }[] = [
    { title: 'Paragraph', keywords: ['text'], content: { type: 'paragraph' } },
    { title: 'Heading', keywords: ['title', 'subtitle'], content: { type: 'heading', attrs: { level: 2 } } },
    {
        title: 'List',
        keywords: ['bullet list', 'ordered list', 'numbered list'],
        content: { type: 'bulletList', content: [{ type: 'listItem', content: [{ type: 'paragraph' }] }] },
    },
    {
        title: 'Quote',
        keywords: ['blockquote', 'cite'],
        content: { type: 'blockquote', content: [{ type: 'paragraph' }] },
    },
    { title: 'Code', keywords: [], content: { type: 'codeBlock' } },
    { title: 'Separator', keywords: ['horizontal-line', 'hr', 'divider'], content: { type: 'horizontalRule' } },
    { title: 'Image', keywords: ['img', 'photo', 'picture'], content: { type: 'wpImage' } },
];

/**
 * What's typed after a slash in a top-level paragraph that holds nothing else,
 * with the cursor at its end, and the paragraph's text to replace. WordPress's
 * slash inserter opens there, searching for that text.
 */
export function slashQuery({ selection }: EditorState): { query: string; from: number; to: number } | null {
    const { $from, empty } = selection;
    const block = $from.parent;
    if (!empty || $from.depth !== 1 || block.type.name !== 'paragraph' || $from.parentOffset !== block.content.size) {
        return null;
    }
    const found = /^\s*\/(\S*)$/.exec(block.textContent);
    return found ? { query: found[1], from: $from.start(), to: $from.end() } : null;
}

declare module '@tiptap/core' {
    interface Commands<ReturnType> {
        inserter: {
            /** Adds a block after the current one, or in place of it when it's an empty paragraph. */
            insertBlock: (content: JSONContent) => ReturnType;
            /** Swaps the current block with the one before (-1) or after (1) it. */
            moveBlock: (direction: -1 | 1) => ReturnType;
            /** Moves the top-level block at index `from` to index `to`. */
            moveBlockTo: (from: number, to: number) => ReturnType;
            /** Removes the current block. */
            deleteBlock: () => ReturnType;
            /**
             * Makes the list holding the cursor bulleted or numbered, keeping what was read about
             * it (Tiptap's own toggle drops it), or turns the block into a list.
             */
            setListType: (type: 'bulletList' | 'orderedList') => ReturnType;
            /** Sets the current top-level paragraph's, heading's, list's or quote's text and background color. */
            setBlockColors: (colors: BlockColors) => ReturnType;
        };
    }
}

/** The wrapper WordPress writes for each new block that takes colors. */
const NEW_WRAPPERS: Record<string, (node: PmNode) => WpBlock> = {
    paragraph: () => ({ name: 'core/paragraph', attrs: {}, open: '<p>' }),
    heading: (node) => ({
        name: 'core/heading',
        attrs: {},
        open: `<h${node.attrs.level as number} class="wp-block-heading">`,
    }),
    bulletList: () => ({ name: 'core/list', attrs: {}, open: '<ul class="wp-block-list">' }),
    orderedList: () => ({ name: 'core/list', attrs: {}, open: '<ol class="wp-block-list">' }),
    blockquote: () => ({ name: 'core/quote', attrs: {}, open: '<blockquote class="wp-block-quote">' }),
};

/** Whether the editor can color a top-level block of this type. */
export const colorable = (type: string) => type in NEW_WRAPPERS;

/** The top-level block holding the selection: a selected block, or the one the cursor is in. */
export function currentBlock({ selection, doc }: EditorState): { index: number; pos: number } | null {
    const { $from } = selection;
    if ($from.depth > 0) return { index: $from.index(0), pos: $from.before(1) };
    return selection instanceof NodeSelection && selection.node.isBlock && doc.childCount > 0
        ? { index: $from.index(0), pos: $from.pos }
        : null;
}

type Gaps = { before?: string; after?: string };

/**
 * A block with the saved text around it changed. That text belongs to its place
 * in the content, not to the block, so it stays put when blocks move or go. A
 * new block has nowhere to keep it, and gets WordPress's blank line.
 */
function withGaps(node: PmNode, gaps: Gaps): PmNode {
    const wp = node.attrs.wp as (Gaps & object) | null;
    if (!wp) return node;
    const next: Record<string, unknown> = { ...wp };
    for (const key of ['before', 'after'] as const) {
        if (key in gaps) {
            if (gaps[key] === undefined) delete next[key];
            else next[key] = gaps[key];
        }
    }
    return node.type.create({ ...node.attrs, wp: next }, node.content, node.marks);
}

const gapBefore = (node: PmNode) => (node.attrs.wp as Gaps | null)?.before;

const Inserter = Extension.create({
    name: 'inserter',
    addCommands() {
        return {
            insertBlock:
                (content) =>
                ({ state, commands }) => {
                    const { selection } = state;
                    const { $from } = selection;
                    // A selected block or a gap between blocks: add it right there.
                    if ($from.depth === 0) {
                        return commands.insertContentAt(selection.to, content);
                    }
                    const block = $from.node(1);
                    const range = { from: $from.before(1), to: $from.after(1) };
                    const empty = block.type.name === 'paragraph' && block.content.size === 0;
                    return commands.insertContentAt(empty ? range : range.to, content);
                },
            moveBlock:
                (direction) =>
                ({ state, commands }) => {
                    const at = currentBlock(state);
                    return at ? commands.moveBlockTo(at.index, at.index + direction) : false;
                },
            moveBlockTo:
                (from, to) =>
                ({ state, tr, dispatch }) => {
                    const { doc, selection } = state;
                    const count = doc.childCount;
                    if (from === to || Math.min(from, to) < 0 || Math.max(from, to) >= count) return false;
                    if (dispatch) {
                        const nodes: PmNode[] = [];
                        doc.forEach((node) => nodes.push(node));
                        // The text between blocks stays with its place in the content.
                        const gaps = nodes.map(gapBefore);
                        const after = (nodes[count - 1].attrs.wp as Gaps | null)?.after;
                        nodes.splice(to, 0, ...nodes.splice(from, 1));
                        const placed = nodes.map((node, i) =>
                            withGaps(node, { before: gaps[i], after: i === count - 1 ? after : undefined }),
                        );
                        tr.replaceWith(0, doc.content.size, placed);
                        const pos = placed.slice(0, to).reduce((sum, node) => sum + node.nodeSize, 0);
                        const at = currentBlock(state);
                        tr.setSelection(
                            selection instanceof NodeSelection || at?.index !== from
                                ? NodeSelection.create(tr.doc, pos)
                                : TextSelection.near(tr.doc.resolve(pos + selection.from - at.pos)),
                        ).scrollIntoView();
                    }
                    return true;
                },
            setListType:
                (type) =>
                ({ state, tr, dispatch, commands }) => {
                    const { $from } = state.selection;
                    for (let depth = $from.depth; depth > 0; depth--) {
                        const node = $from.node(depth);
                        if (node.type.name !== 'bulletList' && node.type.name !== 'orderedList') continue;
                        if (node.type.name === type) return commands.toggleList(type, 'listItem');
                        if (dispatch) tr.setNodeMarkup($from.before(depth), state.schema.nodes[type], node.attrs);
                        return true;
                    }
                    return commands.toggleList(type, 'listItem');
                },
            setBlockColors:
                (colors) =>
                ({ state, tr, dispatch }) => {
                    const at = currentBlock(state);
                    const node = at ? state.doc.child(at.index) : null;
                    const fresh = node ? NEW_WRAPPERS[node.type.name] : undefined;
                    if (!at || !node || !fresh) return false;
                    if (dispatch) {
                        // A new block's wrapper, as WordPress writes it.
                        const wp = (node.attrs.wp as WpBlock | null) ?? fresh(node);
                        tr.setNodeMarkup(at.pos, undefined, { ...node.attrs, wp: withBlockColors(wp, colors) });
                    }
                    return true;
                },
            deleteBlock:
                () =>
                ({ state, tr, dispatch }) => {
                    const at = currentBlock(state);
                    if (!at) return false;
                    if (dispatch) {
                        const { doc } = state;
                        const node = doc.child(at.index);
                        const end = at.pos + node.nodeSize;
                        const next = doc.maybeChild(at.index + 1);
                        const previous = doc.maybeChild(at.index - 1);
                        const after = (node.attrs.wp as Gaps | null)?.after;
                        if (next) {
                            tr.replaceWith(at.pos, end + next.nodeSize, withGaps(next, { before: gapBefore(node) }));
                        } else if (previous) {
                            const start = at.pos - previous.nodeSize;
                            tr.replaceWith(start, end, after === undefined ? previous : withGaps(previous, { after }));
                        } else {
                            tr.replaceWith(0, doc.content.size, state.schema.nodes.paragraph.create());
                        }
                        tr.setSelection(
                            Selection.near(tr.doc.resolve(Math.min(at.pos, tr.doc.content.size))),
                        ).scrollIntoView();
                    }
                    return true;
                },
        };
    },
    addKeyboardShortcuts() {
        // WordPress's shortcuts for these.
        return {
            'Mod-Shift-Alt-t': () => this.editor.commands.moveBlock(-1),
            'Mod-Shift-Alt-y': () => this.editor.commands.moveBlock(1),
            'Shift-Alt-z': () => this.editor.commands.deleteBlock(),
        };
    },
});

/**
 * An inline element with its attributes set as given, in order. ProseMirror sets
 * `style` through `cssText`, which rewrites it (`color:#cf2e2e` becomes
 * `color: rgb(207, 46, 46);`), so WordPress's styles wouldn't save as they were.
 */
function element(tag: string, attrs: Record<string, string | null>) {
    const dom = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) {
        if (value !== null) dom.setAttribute(name, value);
    }
    return { dom, contentDOM: dom };
}

/** WordPress's underline: a span with exactly this style. */
const underline = 'text-decoration: underline;';
const Underline = Mark.create({
    name: 'wpUnderline',
    parseHTML: () => [
        { tag: 'span', getAttrs: (element) => (element.getAttribute('style') === underline ? null : false) },
    ],
    renderHTML: () => element('span', { style: underline }),
    addKeyboardShortcuts() {
        return { 'Mod-u': () => this.editor.commands.toggleMark(this.name) };
    },
});

/**
 * WordPress's text and highlight color: a `mark` whose style and class are kept
 * as they were read, style first, as WordPress writes them.
 */
const InlineColor = Mark.create({
    name: 'wpColor',
    addAttributes() {
        return {
            style: { default: null, parseHTML: (element) => element.getAttribute('style') },
            class: { default: null, parseHTML: (element) => element.getAttribute('class') },
        };
    },
    parseHTML: () => [{ tag: 'mark' }],
    renderHTML: ({ mark }) =>
        element('mark', { style: mark.attrs.style as string | null, class: mark.attrs.class as string | null }),
});

/** The colors a color mark sets: a value from its style, or a palette slug from its class. */
export function colorsOf(attrs: { style: string | null; class: string | null } | null) {
    const style = attrs?.style ?? '';
    const slug = /\bhas-(?!inline-color\b)([\w-]+)-color\b/.exec(attrs?.class ?? '')?.[1] ?? null;
    const background = /(?:^|;)\s*background-color:\s*([^;]+)/.exec(style)?.[1].trim() ?? null;
    return {
        color: /(?:^|;)\s*color:\s*([^;]+)/.exec(style)?.[1].trim() ?? null,
        slug,
        background: background === transparent ? null : background,
    };
}

const transparent = 'rgba(0, 0, 0, 0)';

/**
 * A color mark's attributes as WordPress's format library writes them: a
 * highlight or its transparent stand-in, then a text color, with the palette
 * color's class when the text color is one. Null when it sets neither color.
 */
export function colorMark(colors: { color: string | null; slug: string | null; background: string | null }) {
    if (!colors.color && !colors.slug && !colors.background) return null;
    const styles = [`background-color:${colors.background ?? transparent}`];
    if (colors.slug) {
        return { style: styles.join(';'), class: `has-inline-color has-${colors.slug}-color` };
    }
    if (colors.color) styles.push(`color:${colors.color}`);
    return { style: styles.join(';'), class: 'has-inline-color' };
}

export const extensions = [
    StarterKit.configure({
        // WordPress's formats: no underline, and links without the attributes Tiptap adds.
        underline: false,
        link: { openOnClick: false, autolink: false, HTMLAttributes: { target: null, rel: null, class: null } },
        heading: { levels: [1, 2, 3, 4, 5, 6] },
        trailingNode: false,
    }),
    ...formats,
    Underline,
    InlineColor,
    Wp,
    Inserter,
    Image,
    Locked,
];
