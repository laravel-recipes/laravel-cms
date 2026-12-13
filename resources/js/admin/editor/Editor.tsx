import type { Editor as TiptapEditor } from '@tiptap/core';
import {
    EditorContent,
    NodeViewWrapper,
    ReactNodeViewRenderer,
    type ReactNodeViewProps,
    useEditor,
    useEditorState,
} from '@tiptap/react';
import { useEffect, useState } from 'react';
import { type MediaItem, MediaPicker } from '../media';
import { toContent, toDocument } from './blocks';
import { Image, Locked, extensions } from './extensions';

/**
 * The MIT block editor: edits paragraphs, headings, lists, quotes, separators,
 * code and images, and shows every other block as a locked preview that's
 * saved as it was. `entry` is the entry being edited, which uploads attach to.
 */
export default function Editor({
    content,
    entry,
    canUpload,
    onChange,
}: {
    content: string;
    entry: number;
    canUpload: boolean;
    onChange: (content: string) => void;
}) {
    const editor = useEditor({
        extensions: [
            ...extensions.filter((e) => e !== Locked && e !== Image),
            Locked.extend({ addNodeView: () => ReactNodeViewRenderer(LockedBlock) }),
            Image.configure({ entry, canUpload }).extend({ addNodeView: () => ReactNodeViewRenderer(ImageBlock) }),
        ],
        immediatelyRender: false,
        onCreate: ({ editor }) => {
            editor.commands.setContent(toDocument(content, editor.schema), { emitUpdate: false });
        },
        onUpdate: ({ editor }) => onChange(toContent(editor.state.doc)),
        editorProps: {
            attributes: { class: 'editor-content min-h-[24rem] px-6 py-5 focus:outline-none', 'aria-label': 'Content' },
        },
    });
    return (
        <div className="rounded-sm border border-[#19140035] bg-white">
            {editor && <Toolbar editor={editor} canUpload={canUpload} />}
            <EditorContent editor={editor} />
        </div>
    );
}

function Toolbar({ editor, canUpload }: { editor: TiptapEditor; canUpload: boolean }) {
    const state = useEditorState({
        editor,
        selector: ({ editor }) => ({
            paragraph: editor.isActive('paragraph'),
            h2: editor.isActive('heading', { level: 2 }),
            h3: editor.isActive('heading', { level: 3 }),
            bold: editor.isActive('bold'),
            italic: editor.isActive('italic'),
            link: editor.isActive('link'),
            bullets: editor.isActive('bulletList'),
            numbers: editor.isActive('orderedList'),
            quote: editor.isActive('blockquote'),
            code: editor.isActive('codeBlock'),
        }),
    });
    const chain = () => editor.chain().focus();
    const link = () => {
        const href = window.prompt('Link URL', (editor.getAttributes('link').href as string | undefined) ?? 'https://');
        if (href === null) return;
        if (href === '') chain().unsetLink().run();
        else chain().extendMarkRange('link').setLink({ href }).run();
    };
    const buttons: [string, boolean, () => void][] = [
        ['Paragraph', state.paragraph, () => chain().setParagraph().run()],
        ['H2', state.h2, () => chain().toggleHeading({ level: 2 }).run()],
        ['H3', state.h3, () => chain().toggleHeading({ level: 3 }).run()],
        ['Bold', state.bold, () => chain().toggleBold().run()],
        ['Italic', state.italic, () => chain().toggleItalic().run()],
        ['Link', state.link, link],
        ['List', state.bullets, () => chain().toggleBulletList().run()],
        ['Numbered', state.numbers, () => chain().toggleOrderedList().run()],
        ['Quote', state.quote, () => chain().toggleBlockquote().run()],
        ['Code', state.code, () => chain().toggleCodeBlock().run()],
        ['Separator', false, () => chain().setHorizontalRule().run()],
    ];
    // A new image block opens the media library at once.
    if (canUpload) {
        buttons.push(['Image', false, () => chain().insertContent({ type: 'wpImage' }).run()]);
    }
    return (
        <div
            className="sticky top-0 z-10 flex flex-wrap gap-1 border-b border-[#19140035] bg-white px-3 py-2"
            role="toolbar"
            aria-label="Formatting"
        >
            {buttons.map(([label, active, run]) => (
                <button
                    key={label}
                    type="button"
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={run}
                    aria-pressed={active}
                    className={`rounded-sm px-2 py-1 text-xs ${active ? 'bg-[#1b1b18] text-white' : 'text-[#706f6c] hover:bg-[#1b1b1810] hover:text-[#1b1b18]'}`}
                >
                    {label}
                </button>
            ))}
        </div>
    );
}

/** Text as HTML, for a caption typed into a plain field. */
const escapeHtml = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** A caption's text, without its formatting. */
const captionText = (html: string) => {
    const template = document.createElement('template');
    template.innerHTML = html;
    return template.content.textContent ?? '';
};

/**
 * WordPress's image block: the image, its size, alternative text and caption,
 * and a button to replace it. A new block opens the media library.
 */
function ImageBlock({ node, selected, updateAttributes, deleteNode, extension }: ReactNodeViewProps) {
    const { id, url, alt, caption, sizeSlug } = node.attrs as {
        id: number | null;
        url: string;
        alt: string;
        caption: string;
        sizeSlug: string | null;
    };
    const { entry, canUpload } = extension.options as { entry: number; canUpload: boolean };
    const [picking, setPicking] = useState(!url && canUpload);
    const [item, setItem] = useState<MediaItem | null>(null);

    // The image's sizes, to choose from.
    useEffect(() => {
        if (!id || item?.media.id === id) return;
        void fetch(`/admin/media/library?id=${id}`, { headers: { Accept: 'application/json' } })
            .then((response) => response.json())
            .then((found: MediaItem[]) => setItem(found[0] ?? null));
    }, [id, item]);

    const choose = (picked: MediaItem) => {
        // WordPress's editor shows a new image at its large size, or full when it has none.
        const size = picked.sizes.large ? 'large' : 'full';
        setItem(picked);
        updateAttributes({
            id: picked.media.id,
            url: picked.sizes[size].url,
            alt: alt || picked.media.alt,
            sizeSlug: size,
            // A link to the media file goes to the full-size file.
            href: node.attrs.href === null ? null : picked.url,
        });
        setPicking(false);
    };
    const close = () => {
        setPicking(false);
        if (!url) deleteNode();
    };
    const field = 'mt-1 block w-full rounded-sm border border-[#19140035] px-2 py-1 font-normal';

    return (
        <NodeViewWrapper
            className={`my-3 rounded-sm border px-3 py-3 ${selected ? 'border-[#1b1b18]' : 'border-transparent'}`}
            data-drag-handle
        >
            <div contentEditable={false} className="space-y-2 text-sm">
                {url ? (
                    <img src={url} alt={alt} className="max-h-96 rounded-sm" />
                ) : (
                    <p className="text-[#706f6c]">No image chosen.</p>
                )}
                {url && (
                    <div className="grid grid-cols-[2fr_1fr] gap-3">
                        <label className="block">
                            Alternative text
                            <input
                                value={alt}
                                onChange={(event) => updateAttributes({ alt: event.target.value })}
                                className={field}
                            />
                        </label>
                        <label className="block">
                            Size
                            <select
                                value={sizeSlug ?? ''}
                                disabled={!item}
                                onChange={(event) => {
                                    const size = item?.sizes[event.target.value];
                                    if (size) updateAttributes({ sizeSlug: event.target.value, url: size.url });
                                }}
                                className={field}
                            >
                                {!item?.sizes[sizeSlug ?? ''] && (
                                    <option value={sizeSlug ?? ''}>{sizeSlug ?? 'As saved'}</option>
                                )}
                                {Object.entries(item?.sizes ?? {}).map(([name, size]) => (
                                    <option key={name} value={name}>
                                        {name} ({size.width} × {size.height})
                                    </option>
                                ))}
                            </select>
                        </label>
                        <label className="col-span-2 block">
                            Caption
                            <input
                                value={captionText(caption)}
                                onChange={(event) => updateAttributes({ caption: escapeHtml(event.target.value) })}
                                className={field}
                            />
                        </label>
                    </div>
                )}
                {canUpload && (
                    <button type="button" onClick={() => setPicking(true)} className="underline">
                        {url ? 'Replace image' : 'Choose image'}
                    </button>
                )}
            </div>
            {picking && (
                <MediaPicker
                    title="Image"
                    action={url ? 'Replace' : 'Insert image'}
                    entry={entry}
                    chosen={id}
                    onChoose={choose}
                    onClose={close}
                />
            )}
        </NodeViewWrapper>
    );
}

/** A block the editor keeps as it was: its name, and its saved HTML as a preview. */
function LockedBlock({ node, selected }: ReactNodeViewProps) {
    const name = node.attrs.name as string | null;
    const markup = node.attrs.markup as string;
    const preview = markup.replace(/<!--[\s\S]*?-->/g, '').replace(/<script[\s\S]*?<\/script>/gi, '');
    return (
        <NodeViewWrapper
            className={`locked-block my-3 rounded-sm border border-dashed px-3 py-2 ${selected ? 'border-[#1b1b18]' : 'border-[#19140035]'}`}
            data-drag-handle
        >
            <p className="mb-1 text-xs text-[#706f6c]" contentEditable={false}>
                {name ?? 'Classic content'} · kept as it is
            </p>
            {preview.trim() ? (
                <div
                    className="pointer-events-none opacity-70"
                    contentEditable={false}
                    dangerouslySetInnerHTML={{ __html: preview }}
                />
            ) : (
                <p className="text-xs text-[#706f6c]" contentEditable={false}>
                    No saved HTML: the site renders this block when it publishes.
                </p>
            )}
        </NodeViewWrapper>
    );
}
