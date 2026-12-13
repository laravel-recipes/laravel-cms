/**
 * The editor's content model: the block types it edits, WordPress's inline
 * formatting, and a locked node for every other block. Each node keeps what was
 * read about its block in a `wp` attribute, which `blocks.ts` writes back.
 */

import { Extension, Node, mergeAttributes } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';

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
                    'wpLocked',
                ],
                attributes: { wp: { default: null, keepOnSplit: false, rendered: false } },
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
    draggable: true,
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

export const extensions = [
    StarterKit.configure({
        // WordPress's formats: no underline, and links without the attributes Tiptap adds.
        underline: false,
        link: { openOnClick: false, autolink: false, HTMLAttributes: { target: null, rel: null, class: null } },
        heading: { levels: [1, 2, 3, 4, 5, 6] },
        trailingNode: false,
    }),
    Wp,
    Locked,
];
