import { Link, router, useForm, usePage } from '@inertiajs/react';
import { type FormEvent, useRef, useState } from 'react';
import { accepted, type MediaItem, Thumbnail, upload } from '../../admin/media';
import AdminLayout from '../../layouts/AdminLayout';

interface Props {
    media: {
        data: MediaItem[];
        last_page: number;
        links: { url: string | null; label: string; active: boolean }[];
    };
    search: string;
    /** Why changes are turned off, such as while WordPress still owns the content. */
    locked: string | null;
}

/** WordPress's Media Library: a grid of uploads, newest first, and the chosen one's details. */
export default function Media({ media, search, locked }: Props) {
    const { errors } = usePage<{ errors: Record<string, string> }>().props;
    const [terms, setTerms] = useState(search);
    const [selected, setSelected] = useState<number | null>(null);
    const [uploading, setUploading] = useState(false);
    const input = useRef<HTMLInputElement>(null);
    const item = media.data.find((m) => m.media.id === selected);
    const find = (event: FormEvent) => {
        event.preventDefault();
        router.get('/admin/media', { search: terms || undefined });
    };

    return (
        <AdminLayout
            title="Media Library"
            actions={
                <>
                    <button
                        type="button"
                        onClick={() => input.current?.click()}
                        disabled={uploading || locked !== null}
                        className="rounded-sm border border-[#19140035] px-3 py-1 text-sm hover:border-[#1b1b18] disabled:opacity-50"
                    >
                        {uploading ? 'Uploading…' : 'Add New'}
                    </button>
                    <input
                        ref={input}
                        type="file"
                        accept={accepted}
                        hidden
                        onChange={(event) => {
                            const file = event.target.files?.[0];
                            event.target.value = '';
                            if (file) {
                                setUploading(true);
                                upload(file, null, setSelected, () => setUploading(false));
                            }
                        }}
                    />
                </>
            }
        >
            {locked && <p className="mb-4 rounded-sm bg-amber-50 p-2 text-sm text-amber-900">{locked}</p>}
            {errors.file && <p className="mb-4 text-sm text-[#F53003]">{errors.file}</p>}
            <form onSubmit={find} role="search" className="mb-4 flex justify-end gap-2">
                <input
                    type="search"
                    value={terms}
                    onChange={(event) => setTerms(event.target.value)}
                    aria-label="Search media"
                    className="rounded-sm border border-[#19140035] px-3 py-1.5 text-sm focus:border-[#1b1b18] focus:outline-none"
                />
                <button
                    type="submit"
                    className="rounded-sm border border-[#19140035] px-3 py-1.5 text-sm hover:border-[#1b1b18]"
                >
                    Search
                </button>
            </form>
            <div className="flex items-start gap-6">
                {media.data.length === 0 ? (
                    <p className="flex-1 text-sm text-[#706f6c]">No media found.</p>
                ) : (
                    <ul className="grid flex-1 grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-3">
                        {media.data.map((m) => (
                            <li key={m.media.id}>
                                <button
                                    type="button"
                                    onClick={() => setSelected(m.media.id)}
                                    aria-pressed={selected === m.media.id}
                                    title={m.media.title}
                                    className={`block aspect-square w-full overflow-hidden rounded-sm border-2 bg-white ${selected === m.media.id ? 'border-[#1b1b18]' : 'border-transparent hover:border-[#19140035]'}`}
                                >
                                    <Thumbnail item={m} className="h-full w-full" />
                                </button>
                            </li>
                        ))}
                    </ul>
                )}
                {item && <Details key={item.media.id} item={item} locked={locked} />}
            </div>
            {media.last_page > 1 && (
                <nav className="mt-4 flex gap-3 text-sm" aria-label="Pages">
                    {media.links.map((link, index) =>
                        link.url ? (
                            <Link
                                key={index}
                                href={link.url}
                                className={link.active ? 'font-medium' : 'text-[#706f6c] hover:text-[#1b1b18]'}
                                dangerouslySetInnerHTML={{ __html: link.label }}
                            />
                        ) : (
                            <span
                                key={index}
                                className="text-[#c4c3bf]"
                                dangerouslySetInnerHTML={{ __html: link.label }}
                            />
                        ),
                    )}
                </nav>
            )}
        </AdminLayout>
    );
}

const field = 'mt-1 block w-full rounded-sm border border-[#19140035] px-2 py-1.5 font-normal';

/** WordPress's attachment details: the file's facts and the text people see with it. */
function Details({ item, locked }: { item: MediaItem; locked: string | null }) {
    const { media } = item;
    const form = useForm({
        title: media.title,
        alt: media.alt,
        caption: media.caption,
        description: media.description,
    });
    const disabled = !item.editable || locked !== null;
    const save = (event: FormEvent) => {
        event.preventDefault();
        form.put(`/admin/media/${media.id}`, { preserveScroll: true });
    };
    const destroy = () => {
        if (
            confirm(
                `Delete “${media.title || media.file}” permanently? Entries using it as their featured image lose it.`,
            )
        ) {
            router.delete(`/admin/media/${media.id}`, { preserveScroll: true });
        }
    };

    return (
        <aside className="w-80 shrink-0 space-y-3 rounded-sm border border-[#19140035] bg-white p-4 text-sm">
            <h2 className="font-medium">Attachment details</h2>
            <Thumbnail item={item} className="max-h-48 w-full object-contain" />
            <dl className="space-y-0.5 text-[#706f6c]">
                <dd className="break-all text-[#1b1b18]">{media.file.split('/').pop()}</dd>
                <dd>{media.mime_type}</dd>
                {media.width && media.height && (
                    <dd>
                        {media.width} by {media.height} pixels
                    </dd>
                )}
                {item.date && (
                    <dd>
                        Uploaded {item.date}
                        {media.author && ` by ${media.author}`}
                    </dd>
                )}
            </dl>
            <form onSubmit={save} className="space-y-3">
                {media.mime_type.startsWith('image/') && (
                    <label className="block">
                        Alternative text
                        <textarea
                            rows={2}
                            value={form.data.alt}
                            onChange={(event) => form.setData('alt', event.target.value)}
                            disabled={disabled}
                            className={field}
                        />
                    </label>
                )}
                <label className="block">
                    Title
                    <input
                        value={form.data.title}
                        onChange={(event) => form.setData('title', event.target.value)}
                        disabled={disabled}
                        className={field}
                    />
                </label>
                <label className="block">
                    Caption
                    <textarea
                        rows={2}
                        value={form.data.caption}
                        onChange={(event) => form.setData('caption', event.target.value)}
                        disabled={disabled}
                        className={field}
                    />
                </label>
                <label className="block">
                    Description
                    <textarea
                        rows={3}
                        value={form.data.description}
                        onChange={(event) => form.setData('description', event.target.value)}
                        disabled={disabled}
                        className={field}
                    />
                </label>
                <label className="block">
                    File URL
                    <input readOnly value={item.url} onFocus={(event) => event.target.select()} className={field} />
                </label>
                {(form.errors.alt || form.errors.title) && (
                    <p className="text-[#F53003]">{form.errors.alt || form.errors.title}</p>
                )}
                {!disabled && (
                    <div className="flex items-center justify-between">
                        <button type="button" onClick={destroy} className="text-[#F53003] underline">
                            Delete permanently
                        </button>
                        <button
                            type="submit"
                            disabled={form.processing || !form.isDirty}
                            className="rounded-sm bg-[#1b1b18] px-4 py-1.5 font-medium text-white hover:bg-black disabled:opacity-50"
                        >
                            Save
                        </button>
                    </div>
                )}
            </form>
        </aside>
    );
}
