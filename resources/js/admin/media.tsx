import { router } from '@inertiajs/react';
import { type FormEvent, useEffect, useRef, useState } from 'react';

/** A media library item as the admin's media routes send it. */
export interface MediaItem {
    media: {
        id: number;
        title: string;
        file: string;
        mime_type: string;
        alt: string;
        caption: string;
        description: string;
        width: number | null;
        height: number | null;
        author: string | null;
    };
    url: string;
    /** An image's files by size name, `full` being the original. */
    sizes: Record<string, { url: string; width: number | null; height: number | null }>;
    date: string | null;
    /** Whether this user may change or delete it. */
    editable: boolean;
}

/** The types the upload route accepts, so the file chooser offers only those. */
export const accepted = 'image/*,video/*,audio/*,application/pdf';

/**
 * Uploads one file to the media library, attached to an entry when one is given,
 * and calls `done` with the new item's ID. Errors land in the page's `errors.file`.
 */
export function upload(file: File, entry: number | null, done?: (id: number) => void, settled?: () => void) {
    router.post(
        '/admin/media',
        { file, entry_id: entry },
        {
            forceFormData: true,
            preserveScroll: true,
            preserveState: true,
            onSuccess: (page) => {
                const id = page.flash.uploaded;
                if (typeof id === 'number') {
                    done?.(id);
                }
            },
            onFinish: () => settled?.(),
        },
    );
}

/** A thumbnail for any item: the image itself, or the file's extension. */
export function Thumbnail({ item, className }: { item: MediaItem; className?: string }) {
    if (item.media.mime_type.startsWith('image/')) {
        return <img src={item.url} alt={item.media.alt} loading="lazy" className={`object-cover ${className ?? ''}`} />;
    }
    return (
        <span className={`flex items-center justify-center bg-[#1b1b1808] text-xs text-[#706f6c] ${className ?? ''}`}>
            {item.media.file.split('.').pop()?.toUpperCase()}
        </span>
    );
}

/**
 * WordPress's media dialog, as the featured image and image blocks open it:
 * pick one of the library's newest images, search them, or upload one, which
 * is then picked.
 */
export function MediaPicker({
    title = 'Featured image',
    action = 'Set featured image',
    entry,
    chosen,
    error,
    onChoose,
    onClose,
}: {
    title?: string;
    action?: string;
    entry: number;
    chosen: number | null;
    error?: string;
    onChoose: (item: MediaItem) => void;
    onClose: () => void;
}) {
    const [items, setItems] = useState<MediaItem[] | null>(null);
    const [search, setSearch] = useState('');
    const [selected, setSelected] = useState<number | null>(chosen);
    const [uploading, setUploading] = useState(false);
    const input = useRef<HTMLInputElement>(null);
    const dialog = useRef<HTMLDialogElement>(null);

    const load = async (terms: string, select?: number) => {
        const response = await fetch(`/admin/media/library?search=${encodeURIComponent(terms)}`, {
            headers: { Accept: 'application/json' },
        });
        setItems(await response.json());
        if (select !== undefined) {
            setSelected(select);
        }
    };
    useEffect(() => {
        dialog.current?.showModal();
        void load('');
    }, []);

    const find = (event: FormEvent) => {
        event.preventDefault();
        void load(search);
    };
    const picked = items?.find((item) => item.media.id === selected);

    return (
        <dialog
            ref={dialog}
            onClose={onClose}
            aria-label={title}
            className="m-auto flex h-[80vh] w-[min(56rem,90vw)] flex-col rounded-sm bg-white p-0 text-sm text-[#1b1b18] backdrop:bg-black/50"
        >
            <header className="flex items-center gap-4 border-b border-[#19140035] px-5 py-3">
                <h2 className="text-lg font-medium">{title}</h2>
                <button
                    type="button"
                    onClick={() => input.current?.click()}
                    disabled={uploading}
                    className="rounded-sm border border-[#19140035] px-3 py-1 hover:border-[#1b1b18] disabled:opacity-50"
                >
                    {uploading ? 'Uploading…' : 'Upload files'}
                </button>
                <input
                    ref={input}
                    type="file"
                    accept="image/*"
                    hidden
                    onChange={(event) => {
                        const file = event.target.files?.[0];
                        event.target.value = '';
                        if (file) {
                            setUploading(true);
                            upload(
                                file,
                                entry,
                                (id) => void load('', id),
                                () => setUploading(false),
                            );
                        }
                    }}
                />
                <form onSubmit={find} role="search" className="ml-auto flex gap-2">
                    <input
                        type="search"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        aria-label="Search media"
                        placeholder="Search media"
                        className="rounded-sm border border-[#19140035] px-2 py-1"
                    />
                </form>
                <button type="button" onClick={onClose} aria-label="Close" className="px-1 text-xl text-[#706f6c]">
                    ×
                </button>
            </header>
            {error && <p className="px-5 pt-3 text-[#F53003]">{error}</p>}
            <div className="min-h-0 flex-1 overflow-y-auto p-5">
                {items === null ? (
                    <p className="text-[#706f6c]">Loading…</p>
                ) : items.length === 0 ? (
                    <p className="text-[#706f6c]">No images found. Upload one to use it.</p>
                ) : (
                    <ul className="grid grid-cols-[repeat(auto-fill,minmax(8rem,1fr))] gap-3">
                        {items.map((item) => (
                            <li key={item.media.id}>
                                <button
                                    type="button"
                                    onClick={() => setSelected(item.media.id)}
                                    aria-pressed={selected === item.media.id}
                                    title={item.media.title}
                                    className={`block aspect-square w-full overflow-hidden rounded-sm border-2 ${selected === item.media.id ? 'border-[#1b1b18]' : 'border-transparent hover:border-[#19140035]'}`}
                                >
                                    <Thumbnail item={item} className="h-full w-full" />
                                </button>
                            </li>
                        ))}
                    </ul>
                )}
            </div>
            <footer className="flex items-center justify-between gap-4 border-t border-[#19140035] px-5 py-3">
                <span className="truncate text-[#706f6c]">{picked?.media.file}</span>
                <button
                    type="button"
                    disabled={!picked}
                    onClick={() => picked && onChoose(picked)}
                    className="rounded-sm bg-[#1b1b18] px-4 py-2 font-medium text-white hover:bg-black disabled:opacity-50"
                >
                    {action}
                </button>
            </footer>
        </dialog>
    );
}
