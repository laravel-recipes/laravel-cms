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
                    'wpImage',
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

/**
 * WordPress's image block: an image from the media library at one of its sizes,
 * with alternative text and a caption. Its node view edits them.
 */
export const Image = Node.create<{ entry: number; canUpload: boolean }>({
    name: 'wpImage',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,
    addOptions() {
        return { entry: 0, canUpload: false };
    },
    addAttributes() {
        return {
            id: { default: null, rendered: false },
            url: { default: '', rendered: false },
            alt: { default: '', rendered: false },
            /** The caption as HTML. */
            caption: { default: '', rendered: false },
            sizeSlug: { default: null, rendered: false },
            /** Where its link goes, when it has one: for a link to the media file, the full-size file. */
            href: { default: null, rendered: false },
        };
    },
    parseHTML() {
        return [{ tag: 'figure[data-wp-image]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['figure', mergeAttributes(HTMLAttributes, { 'data-wp-image': '' })];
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
    Image,
    Locked,
];
