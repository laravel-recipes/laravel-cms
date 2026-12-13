import type { Editor as TiptapEditor } from '@tiptap/core';
import {
    EditorContent,
    NodeViewWrapper,
    ReactNodeViewRenderer,
    type ReactNodeViewProps,
    useEditor,
    useEditorState,
} from '@tiptap/react';
import { toContent, toDocument } from './blocks';
import { Locked, extensions } from './extensions';

/**
 * The MIT block editor: edits paragraphs, headings, lists, quotes, separators
 * and code, and shows every other block as a locked preview that's saved as it was.
 */
export default function Editor({ content, onChange }: { content: string; onChange: (content: string) => void }) {
    const editor = useEditor({
        extensions: [
            ...extensions.filter((e) => e !== Locked),
            Locked.extend({ addNodeView: () => ReactNodeViewRenderer(LockedBlock) }),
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
            {editor && <Toolbar editor={editor} />}
            <EditorContent editor={editor} />
        </div>
    );
}

function Toolbar({ editor }: { editor: TiptapEditor }) {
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
