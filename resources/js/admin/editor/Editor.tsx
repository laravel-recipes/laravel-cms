import type { Editor as TiptapEditor } from '@tiptap/core';
import {
    EditorContent,
    NodeViewContent,
    NodeViewWrapper,
    ReactNodeViewRenderer,
    type ReactNodeViewProps,
    useEditor,
    useEditorState,
} from '@tiptap/react';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { type MediaItem, MediaPicker } from '../media';
import { type PaletteColor, paletteCss } from '../../site/palette';
import { type BlockColors, type Wp, blockColors, load, toContent } from './blocks';
import {
    Image,
    Locked,
    colorMark,
    colorable,
    colorsOf,
    currentBlock,
    extensions,
    insertable,
    slashQuery,
} from './extensions';

/**
 * The MIT block editor: edits paragraphs, headings, lists, quotes, separators,
 * code and images, and shows every other block as a locked preview that's
 * saved as it was. `entry` is the entry being edited, which uploads attach to.
 */
export default function Editor({
    content,
    entry,
    canUpload,
    palette,
    onChange,
}: {
    content: string;
    entry: number;
    canUpload: boolean;
    /** The site's palette, which the color picker offers and the content's palette classes show. */
    palette: PaletteColor[];
    onChange: (content: string) => void;
}) {
    // The slash menu's keys, while it's open: it sees them before the editor does.
    const slashKeys = useRef<(event: KeyboardEvent) => boolean>(() => false);
    const editor = useEditor({
        extensions: [
            ...extensions.filter((e) => e !== Locked && e !== Image),
            Locked.extend({ addNodeView: () => ReactNodeViewRenderer(LockedBlock) }),
            Image.configure({ entry, canUpload }).extend({ addNodeView: () => ReactNodeViewRenderer(ImageBlock) }),
        ],
        immediatelyRender: false,
        onCreate: ({ editor }) => load(editor, content),
        onUpdate: ({ editor }) => onChange(toContent(editor.state.doc)),
        editorProps: {
            handleKeyDown: (_, event) => slashKeys.current(event),
            attributes: {
                class: 'editor-content min-h-[24rem] px-6 pt-12 pb-5 focus:outline-none',
                'aria-label': 'Content',
            },
        },
    });
    return (
        <div className="rounded-sm border border-[#19140035] bg-white">
            {palette.length > 0 && <style dangerouslySetInnerHTML={{ __html: paletteCss(palette) }} />}
            {editor && <Toolbar editor={editor} canUpload={canUpload} palette={palette} />}
            <div className="relative">
                <EditorContent editor={editor} />
                {editor && <BlockToolbar editor={editor} palette={palette} />}
            </div>
            {editor && <SlashInserter editor={editor} canUpload={canUpload} keys={slashKeys} />}
        </div>
    );
}

/** Text formatting for the selection, and the inserter. The current block's own controls float above it. */
function Toolbar({
    editor,
    canUpload,
    palette,
}: {
    editor: TiptapEditor;
    canUpload: boolean;
    palette: PaletteColor[];
}) {
    const state = useEditorState({
        editor,
        selector: ({ editor }) => ({
            undo: editor.can().undo(),
            redo: editor.can().redo(),
            bold: editor.isActive('bold'),
            italic: editor.isActive('italic'),
            link: editor.isActive('link'),
            underline: editor.isActive('wpUnderline'),
            strike: editor.isActive('strike'),
            inlineCode: editor.isActive('code'),
            sub: editor.isActive('sub'),
            sup: editor.isActive('sup'),
            kbd: editor.isActive('kbd'),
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
        ['Bold', state.bold, () => chain().toggleBold().run()],
        ['Italic', state.italic, () => chain().toggleItalic().run()],
        ['Link', state.link, link],
        ['Underline', state.underline, () => chain().toggleMark('wpUnderline').run()],
        ['Strikethrough', state.strike, () => chain().toggleStrike().run()],
        ['Inline code', state.inlineCode, () => chain().toggleCode().run()],
        ['Subscript', state.sub, () => chain().toggleMark('sub').run()],
        ['Superscript', state.sup, () => chain().toggleMark('sup').run()],
        ['Keyboard input', state.kbd, () => chain().toggleMark('kbd').run()],
    ];
    return (
        <div
            className="sticky top-0 z-20 flex flex-wrap gap-1 border-b border-[#19140035] bg-white px-3 py-2"
            role="toolbar"
            aria-label="Formatting"
        >
            <BlockInserter editor={editor} canUpload={canUpload} />
            <ToolbarButton label="Undo" shortcut="Ctrl+Z" disabled={!state.undo} onClick={() => chain().undo().run()} />
            <ToolbarButton
                label="Redo"
                shortcut="Ctrl+Shift+Z"
                disabled={!state.redo}
                onClick={() => chain().redo().run()}
            />
            <span className="mx-1 w-px self-stretch bg-[#19140035]" aria-hidden />
            {buttons.map(([label, active, run]) => (
                <ToolbarButton key={label} label={label} active={active} onClick={run} />
            ))}
            <ColorPicker editor={editor} palette={palette} />
        </div>
    );
}

function ToolbarButton({
    label,
    active,
    disabled = false,
    shortcut,
    onClick,
}: {
    label: string;
    /** Whether it's on, for a button that toggles; others have no pressed state. */
    active?: boolean;
    disabled?: boolean;
    shortcut?: string;
    onClick: () => void;
}) {
    return (
        <button
            type="button"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onClick}
            disabled={disabled}
            aria-pressed={active}
            title={shortcut ? `${label} (${shortcut})` : undefined}
            aria-keyshortcuts={shortcut}
            className={`rounded-sm px-2 py-1 text-xs ${active ? 'bg-[#1b1b18] text-white' : 'text-[#706f6c] hover:bg-[#1b1b1810] hover:text-[#1b1b18]'} disabled:opacity-40`}
        >
            {label}
        </button>
    );
}

/**
 * WordPress's block toolbar: the current block's type, moving and removing it,
 * floating above the block while the editor has focus. It acts on the whole
 * top-level block, so it works in an image's caption and on a selected locked block.
 */
function BlockToolbar({ editor, palette }: { editor: TiptapEditor; palette: PaletteColor[] }) {
    const state = useEditorState({
        editor,
        selector: ({ editor }) => {
            const at = currentBlock(editor.state);
            const node = at ? editor.state.doc.child(at.index) : null;
            return {
                focused: editor.isFocused,
                pos: at?.pos ?? null,
                index: at?.index ?? null,
                // Its type changes only for text blocks; an image, separator or locked block keeps its own.
                text: Boolean(
                    node &&
                    ['paragraph', 'heading', 'bulletList', 'orderedList', 'blockquote', 'codeBlock'].includes(
                        node.type.name,
                    ),
                ),
                paragraph:
                    editor.isActive('paragraph') &&
                    !editor.isActive('bulletList') &&
                    !editor.isActive('orderedList') &&
                    !editor.isActive('blockquote'),
                h2: editor.isActive('heading', { level: 2 }),
                h3: editor.isActive('heading', { level: 3 }),
                bullets: editor.isActive('bulletList'),
                numbers: editor.isActive('orderedList'),
                quote: editor.isActive('blockquote'),
                code: editor.isActive('codeBlock'),
                up: editor.can().moveBlock(-1),
                down: editor.can().moveBlock(1),
                remove: editor.can().deleteBlock(),
                // Paragraphs, headings, lists and quotes take a text and background color, as in WordPress.
                colors: node && colorable(node.type.name) ? blockColors(node.attrs.wp as Wp | null) : null,
            };
        },
    });
    const bar = useRef<HTMLDivElement>(null);
    const [top, setTop] = useState<number | null>(null);
    // Pressing the drag handle takes focus from the editor; the toolbar stays until the drag ends.
    const [held, setHeld] = useState(false);
    const dragging = useRef<number | null>(null);
    const [line, setLine] = useState<number | null>(null);
    const [moving, setMoving] = useState(false);
    const pointer = useRef<number | null>(null);

    // While a block is dragged, the window scrolls when the pointer nears its bottom edge, or its
    // top edge below the sticky formatting toolbar, faster the closer it gets.
    useEffect(() => {
        if (!moving) return;
        const edge = 60;
        let frame = 0;
        const step = () => {
            const y = pointer.current;
            if (y !== null) {
                const toolbar =
                    editor.view.dom.parentElement?.parentElement?.previousElementSibling?.getBoundingClientRect();
                const top = (toolbar && toolbar.top <= 1 ? toolbar.bottom : 0) + edge;
                const bottom = window.innerHeight - edge;
                const depth = y < top ? y - top : y > bottom ? y - bottom : 0;
                if (depth)
                    window.scrollBy(0, Math.sign(depth) * Math.ceil((Math.min(Math.abs(depth), edge) / edge) * 20));
            }
            frame = requestAnimationFrame(step);
        };
        frame = requestAnimationFrame(step);
        return () => cancelAnimationFrame(frame);
    }, [moving, editor]);
    // The pointer, anywhere on the page, while a block is dragged.
    useEffect(() => {
        const track = (event: DragEvent) => {
            if (dragging.current !== null) pointer.current = event.clientY;
        };
        document.addEventListener('dragover', track, true);
        return () => document.removeEventListener('dragover', track, true);
    }, []);

    useEffect(() => {
        if (!held) return;
        const released = () => {
            if (dragging.current !== null) return;
            setHeld(false);
            editor.commands.focus();
        };
        window.addEventListener('mouseup', released);
        return () => window.removeEventListener('mouseup', released);
    }, [held, editor]);

    // A dragged block drops between top-level blocks only, never inside a list or quote,
    // so these see the drag before ProseMirror does.
    useEffect(() => {
        const area = editor.view.dom.parentElement?.parentElement;
        if (!area) return;
        const over = (event: DragEvent) => {
            if (dragging.current === null) return;
            event.preventDefault();
            event.stopPropagation();
            if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
            setLine(gapAt(editor, area, event.clientY).line);
        };
        const dropped = (event: DragEvent) => {
            const from = dragging.current;
            if (from === null) return;
            event.preventDefault();
            event.stopPropagation();
            const gap = gapAt(editor, area, event.clientY).index;
            editor
                .chain()
                .focus()
                .moveBlockTo(from, gap > from ? gap - 1 : gap)
                .run();
        };
        area.addEventListener('dragover', over, true);
        area.addEventListener('drop', dropped, true);
        return () => {
            area.removeEventListener('dragover', over, true);
            area.removeEventListener('drop', dropped, true);
        };
    }, [editor]);

    // Layout that moves the block without an edit, such as an image loading or the window resizing.
    const [, relayout] = useState(0);
    useEffect(() => {
        const update = () => relayout((n) => n + 1);
        const observer = new ResizeObserver(update);
        observer.observe(editor.view.dom);
        // Scrolling pins it under the sticky formatting toolbar.
        window.addEventListener('scroll', update, { passive: true });
        return () => {
            observer.disconnect();
            window.removeEventListener('scroll', update);
        };
    }, [editor]);
    useLayoutEffect(() => {
        const block = state.pos === null ? null : (editor.view.nodeDOM(state.pos) as HTMLElement | null);
        const parent = bar.current?.offsetParent;
        if (!block || !parent || !bar.current) return setTop(null);
        const area = parent.getBoundingClientRect();
        const rect = block.getBoundingClientRect();
        const height = bar.current.offsetHeight;
        // The formatting toolbar sticks to the top of the window; stay below it, but within the block.
        const sticky = parent.previousElementSibling?.getBoundingClientRect().bottom ?? area.top;
        const pinned = Math.min(sticky + 6, rect.bottom - height) - area.top;
        setTop(Math.max(rect.top - area.top - height - 6, pinned, 0));
    });

    const dropLine = line !== null && (
        <div
            aria-hidden
            className="pointer-events-none absolute right-6 left-6 z-10 h-0.5 bg-[#1b1b18]"
            style={{ top: line - 1 }}
        />
    );
    if (state.pos === null || state.index === null || !(state.focused || held)) return dropLine || null;
    const { pos, index } = state;
    const chain = () => editor.chain().focus();
    const types: [string, boolean, () => void][] = [
        ['Paragraph', state.paragraph, () => chain().setParagraph().run()],
        ['H2', state.h2, () => chain().toggleHeading({ level: 2 }).run()],
        ['H3', state.h3, () => chain().toggleHeading({ level: 3 }).run()],
        ['List', state.bullets, () => chain().setListType('bulletList').run()],
        ['Numbered', state.numbers, () => chain().setListType('orderedList').run()],
        ['Quote', state.quote, () => chain().toggleBlockquote().run()],
        ['Code', state.code, () => chain().toggleCodeBlock().run()],
    ];
    const divider = <span className="mx-1 w-px self-stretch bg-[#19140035]" aria-hidden />;
    return (
        <>
            {dropLine}
            <div
                ref={bar}
                role="toolbar"
                aria-label="Block tools"
                style={{ top: top ?? 0, visibility: top === null ? 'hidden' : undefined }}
                className="absolute left-4 z-10 flex gap-1 rounded-sm border border-[#1b1b18] bg-white px-1 py-1 shadow-sm"
            >
                {state.text && (
                    <>
                        {types.map(([label, active, run]) => (
                            <ToolbarButton key={label} label={label} active={active} onClick={run} />
                        ))}
                        {divider}
                    </>
                )}
                {state.colors && (
                    <>
                        <BlockColorPicker editor={editor} palette={palette} current={state.colors} />
                        {divider}
                    </>
                )}
                <span
                    draggable
                    role="button"
                    aria-label="Drag to move"
                    title="Drag to move"
                    onMouseDown={() => setHeld(true)}
                    onDragStart={(event) => {
                        dragging.current = index;
                        setMoving(true);
                        event.dataTransfer.effectAllowed = 'move';
                        event.dataTransfer.setData('application/x-laravel-cms-block', String(index));
                        const block = editor.view.nodeDOM(pos);
                        if (block instanceof HTMLElement) event.dataTransfer.setDragImage(block, 0, 0);
                    }}
                    onDragEnd={() => {
                        dragging.current = null;
                        pointer.current = null;
                        setMoving(false);
                        setLine(null);
                        setHeld(false);
                        editor.commands.focus();
                    }}
                    className="cursor-grab rounded-sm px-2 py-1 text-xs text-[#706f6c] select-none hover:bg-[#1b1b1810] hover:text-[#1b1b18] active:cursor-grabbing"
                >
                    ⠿ Drag
                </span>
                <ToolbarButton
                    label="Move up"
                    shortcut="Ctrl+Shift+Alt+T"
                    disabled={!state.up}
                    onClick={() => chain().moveBlock(-1).run()}
                />
                <ToolbarButton
                    label="Move down"
                    shortcut="Ctrl+Shift+Alt+Y"
                    disabled={!state.down}
                    onClick={() => chain().moveBlock(1).run()}
                />
                {divider}
                <ToolbarButton
                    label="Delete block"
                    shortcut="Shift+Alt+Z"
                    disabled={!state.remove}
                    onClick={() => chain().deleteBlock().run()}
                />
            </div>
        </>
    );
}

/** The gap between top-level blocks nearest `y`: its index, and where its line goes in `area`. */
function gapAt(editor: TiptapEditor, area: HTMLElement, y: number) {
    const rects: DOMRect[] = [];
    let pos = 0;
    editor.state.doc.forEach((node) => {
        const dom = editor.view.nodeDOM(pos);
        if (dom instanceof HTMLElement) rects.push(dom.getBoundingClientRect());
        pos += node.nodeSize;
    });
    const index = rects.filter((rect) => y > rect.top + rect.height / 2).length;
    const [above, below] = [rects[index - 1], rects[index]];
    const at = above && below ? (above.bottom + below.top) / 2 : below ? below.top - 4 : (above?.bottom ?? 0) + 4;
    return { index, line: at - area.getBoundingClientRect().top };
}

/**
 * WordPress's block color panel: the current paragraph's, heading's, list's or quote's text and
 * background, from the site's palette or a custom value.
 */
function BlockColorPicker({
    editor,
    palette,
    current,
}: {
    editor: TiptapEditor;
    palette: PaletteColor[];
    current: BlockColors;
}) {
    const [open, setOpen] = useState(false);
    const panel = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (!open) return;
        const outside = (event: MouseEvent) => {
            if (!panel.current?.contains(event.target as globalThis.Node)) setOpen(false);
        };
        document.addEventListener('mousedown', outside);
        return () => document.removeEventListener('mousedown', outside);
    }, [open]);

    const apply = (colors: BlockColors) => editor.chain().setBlockColors(colors).run();
    const offered = palette.filter((color) => !color.hidden);
    const colored = Boolean(current.textSlug || current.text || current.backgroundSlug || current.background);
    const swatch = (value: string | null) => (value && /^#[0-9a-f]{6}$/i.test(value) ? value : '#000000');
    const field = 'flex items-center justify-between gap-3 py-1 text-xs text-[#706f6c]';
    const row = (label: string, chosen: string | null, pick: (slug: string) => void) =>
        offered.length > 0 && (
            <div className="mt-1 flex flex-wrap gap-1.5" role="group" aria-label={`${label}s`}>
                {offered.map((color) => (
                    <button
                        key={color.slug}
                        type="button"
                        title={color.name}
                        aria-label={`${label}: ${color.name}`}
                        aria-pressed={chosen === color.slug}
                        onMouseDown={(event) => event.preventDefault()}
                        onClick={() => pick(color.slug)}
                        style={{ background: color.color }}
                        className={`h-6 w-6 rounded-full border border-[#19140035] ${chosen === color.slug ? 'ring-2 ring-[#1b1b18] ring-offset-1' : ''}`}
                    />
                ))}
            </div>
        );

    return (
        <div ref={panel} className="relative">
            <button
                type="button"
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => setOpen(!open)}
                aria-expanded={open}
                aria-haspopup="dialog"
                aria-label="Block color"
                className={`rounded-sm px-2 py-1 text-xs ${colored || open ? 'bg-[#1b1b18] text-white' : 'text-[#706f6c] hover:bg-[#1b1b1810] hover:text-[#1b1b18]'}`}
            >
                Color
            </button>
            {open && (
                <div
                    role="dialog"
                    aria-label="Block color"
                    className="absolute top-full left-0 z-30 mt-1 w-64 rounded-sm border border-[#19140035] bg-white p-3 shadow-lg"
                >
                    <p className="text-sm">Text</p>
                    {row('Block text color', current.textSlug, (slug) =>
                        apply({ ...current, textSlug: slug, text: null }),
                    )}
                    <label className={field}>
                        Custom
                        <input
                            type="color"
                            aria-label="Custom block text color"
                            value={swatch(current.text)}
                            onChange={(event) => apply({ ...current, textSlug: null, text: event.target.value })}
                        />
                    </label>
                    <p className="mt-2 border-t border-[#19140035] pt-2 text-sm">Background</p>
                    {row('Block background color', current.backgroundSlug, (slug) =>
                        apply({ ...current, backgroundSlug: slug, background: null }),
                    )}
                    <label className={field}>
                        Custom
                        <input
                            type="color"
                            aria-label="Custom block background color"
                            value={swatch(current.background)}
                            onChange={(event) =>
                                apply({ ...current, backgroundSlug: null, background: event.target.value })
                            }
                        />
                    </label>
                    <div className="mt-2 flex gap-3 text-xs">
                        <button
                            type="button"
                            onClick={() => apply({ ...current, textSlug: null, text: null })}
                            className="underline"
                        >
                            Clear text
                        </button>
                        <button
                            type="button"
                            onClick={() => apply({ ...current, backgroundSlug: null, background: null })}
                            className="underline"
                        >
                            Clear background
                        </button>
                    </div>
                </div>
            )}
        </div>
    );
}

/**
 * WordPress's text and highlight color for the selected text, from the site's
 * palette or a custom value. As in WordPress, a palette text color is written as
 * its `has-*-color` class, so it follows the palette, and a highlight as its value.
 */
function ColorPicker({ editor, palette }: { editor: TiptapEditor; palette: PaletteColor[] }) {
    const [open, setOpen] = useState(false);
    const panel = useRef<HTMLDivElement>(null);
    const current = useEditorState({
        editor,
        selector: ({ editor }) =>
            colorsOf(
                editor.isActive('wpColor')
                    ? (editor.getAttributes('wpColor') as { style: string | null; class: string | null })
                    : null,
            ),
    });

    useEffect(() => {
        if (!open) return;
        const outside = (event: MouseEvent) => {
            if (!panel.current?.contains(event.target as globalThis.Node)) setOpen(false);
        };
        document.addEventListener('mousedown', outside);
        return () => document.removeEventListener('mousedown', outside);
    }, [open]);

    const apply = (colors: typeof current) => {
        const attrs = colorMark(colors);
        const chain = editor.chain().extendMarkRange('wpColor');
        (attrs ? chain.setMark('wpColor', attrs) : chain.unsetMark('wpColor')).run();
    };
    const swatch = (value: string | null) => (value && /^#[0-9a-f]{6}$/i.test(value) ? value : '#000000');
    const colored = Boolean(current.color || current.slug || current.background);
    const field = 'flex items-center justify-between gap-3 py-1 text-xs text-[#706f6c]';
    const offered = palette.filter((color) => !color.hidden);
    const swatches = (label: string, chosen: (color: PaletteColor) => boolean, pick: (color: PaletteColor) => void) =>
        offered.length > 0 && (
            <div className="mt-1 flex flex-wrap gap-1.5" role="group" aria-label={`${label}s`}>
                {offered.map((color) => (
                    <button
                        key={color.slug}
                        type="button"
                        title={color.name}
                        aria-label={`${label}: ${color.name}`}
                        aria-pressed={chosen(color)}
                        onMouseDown={(event) => event.preventDefault()}
                        onClick={() => pick(color)}
                        style={{ background: color.color }}
                        className={`h-6 w-6 rounded-full border border-[#19140035] ${chosen(color) ? 'ring-2 ring-[#1b1b18] ring-offset-1' : ''}`}
                    />
                ))}
            </div>
        );

    return (
        <div ref={panel} className="relative">
            <button
                type="button"
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => setOpen(!open)}
                aria-expanded={open}
                aria-haspopup="dialog"
                aria-pressed={colored}
                className={`rounded-sm px-2 py-1 text-xs ${colored || open ? 'bg-[#1b1b18] text-white' : 'text-[#706f6c] hover:bg-[#1b1b1810] hover:text-[#1b1b18]'}`}
            >
                Color
            </button>
            {open && (
                <div
                    role="dialog"
                    aria-label="Color"
                    className="absolute top-full right-0 z-20 mt-1 w-64 rounded-sm border border-[#19140035] bg-white p-3 shadow-lg"
                >
                    <p className="text-sm">Text</p>
                    {swatches(
                        'Text color',
                        (color) => current.slug === color.slug,
                        (color) => apply({ ...current, color: null, slug: color.slug }),
                    )}
                    {current.slug && !offered.some((color) => color.slug === current.slug) && (
                        <p className="mt-1 text-xs text-[#706f6c]">
                            Theme color “{current.slug}”, not in this site's palette
                        </p>
                    )}
                    <label className={field}>
                        Custom
                        <input
                            type="color"
                            aria-label="Custom text color"
                            value={swatch(current.color)}
                            onChange={(event) => apply({ ...current, color: event.target.value, slug: null })}
                        />
                    </label>
                    <p className="mt-2 border-t border-[#19140035] pt-2 text-sm">Highlight</p>
                    {swatches(
                        'Highlight color',
                        (color) => current.background?.toLowerCase() === color.color.toLowerCase(),
                        (color) => apply({ ...current, background: color.color }),
                    )}
                    <label className={field}>
                        Custom
                        <input
                            type="color"
                            aria-label="Custom highlight color"
                            value={swatch(current.background)}
                            onChange={(event) => apply({ ...current, background: event.target.value })}
                        />
                    </label>
                    <div className="mt-2 flex gap-3 text-xs">
                        <button
                            type="button"
                            onClick={() => apply({ ...current, color: null, slug: null })}
                            className="underline"
                        >
                            Clear text
                        </button>
                        <button
                            type="button"
                            onClick={() => apply({ ...current, background: null })}
                            className="underline"
                        >
                            Clear highlight
                        </button>
                    </div>
                </div>
            )}
        </div>
    );
}

/**
 * WordPress's block inserter: a searchable list of the blocks the editor edits.
 * The chosen block goes after the current one, or replaces it when it's an
 * empty paragraph. A new image block opens the media library at once.
 */
function BlockInserter({ editor, canUpload }: { editor: TiptapEditor; canUpload: boolean }) {
    const [open, setOpen] = useState(false);
    const [search, setSearch] = useState('');
    const [active, setActive] = useState(0);
    const panel = useRef<HTMLDivElement>(null);
    const blocks = matching(search, canUpload);

    useEffect(() => {
        if (!open) return;
        const outside = (event: MouseEvent) => {
            if (!panel.current?.contains(event.target as globalThis.Node)) setOpen(false);
        };
        document.addEventListener('mousedown', outside);
        return () => document.removeEventListener('mousedown', outside);
    }, [open]);

    const close = () => {
        setOpen(false);
        editor.commands.focus();
    };
    const insert = (index: number) => {
        const block = blocks[index];
        if (!block) return;
        setOpen(false);
        editor.chain().focus().insertBlock(block.content).scrollIntoView().run();
    };
    const keys = (event: React.KeyboardEvent) => {
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            const step = event.key === 'ArrowDown' ? 1 : -1;
            setActive((index) => (index + step + blocks.length) % Math.max(blocks.length, 1));
        } else if (event.key === 'Enter') {
            event.preventDefault();
            insert(active);
        } else if (event.key === 'Escape') {
            event.preventDefault();
            close();
        }
    };

    return (
        <div ref={panel} className="relative mr-1">
            <button
                type="button"
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => {
                    setSearch('');
                    setActive(0);
                    setOpen(!open);
                }}
                aria-expanded={open}
                aria-haspopup="dialog"
                aria-label="Add block"
                title="Add block"
                className={`rounded-sm px-2 py-1 text-xs ${open ? 'bg-[#1b1b18] text-white' : 'border border-[#19140035] text-[#1b1b18] hover:bg-[#1b1b1810]'}`}
            >
                + Add block
            </button>
            {open && (
                <div
                    role="dialog"
                    aria-label="Add block"
                    className="absolute top-full left-0 z-20 mt-1 w-64 rounded-sm border border-[#19140035] bg-white p-2 shadow-lg"
                >
                    <input
                        autoFocus
                        type="search"
                        value={search}
                        onChange={(event) => {
                            setSearch(event.target.value);
                            setActive(0);
                        }}
                        onKeyDown={keys}
                        placeholder="Search"
                        aria-label="Search for a block"
                        aria-controls="block-inserter"
                        aria-activedescendant={blocks[active] ? `block-inserter-${blocks[active].title}` : undefined}
                        className="mb-2 block w-full rounded-sm border border-[#19140035] px-2 py-1 text-sm"
                    />
                    <BlockOptions
                        id="block-inserter"
                        blocks={blocks}
                        active={active}
                        onActive={setActive}
                        onChoose={insert}
                    />
                </div>
            )}
        </div>
    );
}

/** The blocks whose title or one of whose keywords contains `search`, as WordPress's inserter searches. */
function matching(search: string, canUpload: boolean) {
    const term = search.trim().toLowerCase();
    return insertable.filter(
        (block) =>
            (canUpload || block.content.type !== 'wpImage') &&
            [block.title, ...block.keywords].some((word) => word.toLowerCase().includes(term)),
    );
}

function BlockOptions({
    id,
    blocks,
    active,
    onActive,
    onChoose,
}: {
    id: string;
    blocks: typeof insertable;
    active: number;
    onActive: (index: number) => void;
    onChoose: (index: number) => void;
}) {
    if (!blocks.length) {
        return <p className="px-2 py-1.5 text-sm text-[#706f6c]">No results found.</p>;
    }
    return (
        <ul id={id} role="listbox" aria-label="Blocks" className="max-h-72 overflow-y-auto">
            {blocks.map((block, index) => (
                <li
                    key={block.title}
                    id={`${id}-${block.title}`}
                    role="option"
                    aria-selected={index === active}
                    onMouseEnter={() => onActive(index)}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => onChoose(index)}
                    className={`cursor-pointer rounded-sm px-2 py-1.5 text-sm ${index === active ? 'bg-[#1b1b18] text-white' : 'text-[#1b1b18]'}`}
                >
                    {block.title}
                </li>
            ))}
        </ul>
    );
}

/**
 * WordPress's slash inserter: typing `/` in an empty paragraph lists the blocks
 * matching what follows it, at the cursor. Arrow keys move, Enter or Tab puts the
 * block in place of the paragraph, and Escape closes it, leaving the text.
 */
function SlashInserter({
    editor,
    canUpload,
    keys,
}: {
    editor: TiptapEditor;
    canUpload: boolean;
    keys: React.MutableRefObject<(event: KeyboardEvent) => boolean>;
}) {
    const slash = useEditorState({ editor, selector: ({ editor }) => slashQuery(editor.state) });
    const [active, setActive] = useState(0);
    // The paragraph whose menu Escape closed, which stays closed until the slash goes.
    const [dismissed, setDismissed] = useState<number | null>(null);
    const query = slash?.query ?? null;
    useEffect(() => setActive(0), [query]);
    useEffect(() => {
        if (!slash) setDismissed(null);
    }, [slash]);

    const open = slash !== null && slash.from !== dismissed;
    const blocks = open ? matching(slash.query, canUpload) : [];
    const insert = (index: number) => {
        const block = blocks[index];
        if (!slash || !block) return;
        editor.chain().focus().deleteRange(slash).insertBlock(block.content).scrollIntoView().run();
    };

    keys.current = (event) => {
        if (!open || !slash) return false;
        if (event.key === 'Escape') {
            setDismissed(slash.from);
            return true;
        }
        if (!blocks.length) return false;
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            const step = event.key === 'ArrowDown' ? 1 : -1;
            setActive((index) => (index + step + blocks.length) % blocks.length);
            return true;
        }
        if (event.key === 'Enter' || event.key === 'Tab') {
            insert(active);
            return true;
        }
        return false;
    };

    if (!open || !slash) return null;
    const at = editor.view.coordsAtPos(slash.to);
    return (
        <div
            role="dialog"
            aria-label="Blocks matching the slash command"
            style={{ position: 'fixed', top: at.bottom + 4, left: at.left }}
            className="z-20 w-64 rounded-sm border border-[#19140035] bg-white p-2 shadow-lg"
        >
            <BlockOptions id="slash-inserter" blocks={blocks} active={active} onActive={setActive} onChoose={insert} />
        </div>
    );
}

/**
 * WordPress's image block: the image, its size, alternative text and caption,
 * and a button to replace it. A new block opens the media library.
 */
function ImageBlock({ node, selected, updateAttributes, deleteNode, extension }: ReactNodeViewProps) {
    const { id, url, alt, sizeSlug } = node.attrs as {
        id: number | null;
        url: string;
        alt: string;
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
                    </div>
                )}
                {canUpload && (
                    <button type="button" onClick={() => setPicking(true)} className="underline">
                        {url ? 'Replace image' : 'Choose image'}
                    </button>
                )}
            </div>
            {/* The caption, edited in place with the toolbar's Bold, Italic and Link. */}
            <p className="mt-2 text-sm" contentEditable={false} hidden={!url}>
                Caption
            </p>
            <NodeViewContent
                hidden={!url}
                className="mt-1 min-h-[2rem] rounded-sm border border-[#19140035] px-2 py-1 text-sm"
            />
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
