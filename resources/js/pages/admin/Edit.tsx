import { router, useForm, usePage } from '@inertiajs/react';
import type { PaletteColor } from '../../site/palette';
import { type FormEvent, type KeyboardEvent, type ReactNode, useEffect, useState } from 'react';
import Editor from '../../admin/editor/Editor';
import { firstError, postJson } from '../../admin/json';
import { MediaPicker } from '../../admin/media';
import AdminLayout from '../../layouts/AdminLayout';

interface Props {
    entry: {
        id: number;
        kind: 'post' | 'page';
        title: string;
        content: string;
        status: string;
        url: string | null;
        updated: string | null;
        /** Its category IDs and tag names. Pages have none. */
        categories: number[];
        tags: string[];
        /** Its featured image, if it has one. */
        featured: Featured | null;
        seo_title: string | null;
        seo_description: string | null;
        seo_canonical: string | null;
        seo_noindex: boolean;
    };
    /** Every category, to choose from. */
    categories: { id: number; name: string; parent_id: number | null }[];
    /** The site's Yoast templates, used when the entry has none of its own. */
    seo_defaults: { title: string | null; description: string | null };
    /** The statuses this user may give it. */
    statuses: { value: string; label: string }[];
    /** Why saving is turned off, such as while WordPress still owns the content. */
    locked: string | null;
    /** Whether this user may open the media library, as WordPress's `upload_files`. */
    can_upload: boolean;
    palette: PaletteColor[];
    /**
     * Where typing autosaves: into the user's own draft itself, into their separate copy for
     * anything else, or nowhere while WordPress owns the content.
     */
    autosaves: 'draft' | 'copy' | null;
    /** The user's autosave copy, when it's newer than the entry and differs from it. */
    autosave: { title: string; content: string; saved: string } | null;
    /** Whether this user may add categories here, as WordPress's `manage_categories`. */
    can_add_categories: boolean;
}

/** How long after the last keystroke a draft saves itself, in milliseconds. */
const AUTOSAVE_DELAY = 10_000;

type Featured = { id: number; url: string; alt: string };

/** WordPress's edit screen: the title and editor in the middle, and Publish in the sidebar. */
export default function Edit({
    entry,
    categories,
    seo_defaults,
    statuses,
    locked,
    can_upload,
    palette,
    autosaves,
    autosave,
    can_add_categories,
}: Props) {
    const { errors } = usePage<{ errors: Record<string, string> }>().props;
    const [allCategories, setAllCategories] = useState(categories);
    useEffect(() => setAllCategories(categories), [categories]);
    const [featured, setFeatured] = useState<Featured | null>(entry.featured);
    const [picking, setPicking] = useState(false);
    const form = useForm({
        title: entry.title,
        content: entry.content,
        status: entry.status,
        categories: entry.categories,
        tags: entry.tags,
        seo_title: entry.seo_title ?? '',
        seo_description: entry.seo_description ?? '',
        seo_canonical: entry.seo_canonical ?? '',
        seo_noindex: entry.seo_noindex,
        featured_media_id: entry.featured?.id ?? null,
    });
    const feature = (image: Featured | null) => {
        setFeatured(image);
        form.setData('featured_media_id', image?.id ?? null);
    };
    const noun = entry.kind === 'page' ? 'Page' : 'Post';

    // As in WordPress, leaving with unsaved changes asks first: the browser's own prompt when the
    // tab closes or reloads, and ours for links in the admin. Saving clears it once it succeeds.
    const unsaved = form.isDirty && locked === null;
    useEffect(() => {
        if (!unsaved) return;
        const unload = (event: BeforeUnloadEvent) => event.preventDefault();
        window.addEventListener('beforeunload', unload);
        const off = router.on('before', (event) => {
            const { url, method } = event.detail.visit;
            if (method === 'put' && url.pathname === `/admin/entries/${entry.id}`) return;
            if (!window.confirm('The changes you made will be lost if you navigate away from this page.')) {
                event.preventDefault();
            }
        });
        return () => {
            window.removeEventListener('beforeunload', unload);
            off();
        };
    }, [unsaved, entry.id]);
    // As in WordPress, typing autosaves a few seconds after it stops. The author's own draft takes
    // the title and content itself, so they stop counting as unsaved; anything else keeps them in
    // the user's separate copy and stays unsaved until Save. Status, terms and SEO wait for Save.
    const [updated, setUpdated] = useState(entry.updated);
    const [autosaving, setAutosaving] = useState(false);
    const [autosaved, setAutosaved] = useState<string | null>(null);
    // The copy the edit screen offers, and the content the editor opened with, which restoring
    // the copy replaces.
    const [offered, setOffered] = useState(autosave);
    useEffect(() => setOffered(autosave), [autosave]);
    const [opened, setOpened] = useState({ content: entry.content, version: 0 });
    const restore = () => {
        if (!offered) return;
        form.setData((data) => ({ ...data, title: offered.title, content: offered.content }));
        setOpened((was) => ({ content: offered.content, version: was.version + 1 }));
        setOffered(null);
    };
    const [kept, setKept] = useState({ title: entry.title, content: entry.content });
    useEffect(() => setKept({ title: entry.title, content: entry.content }), [entry.title, entry.content]);
    const { title, content } = form.data;
    const typed = title !== kept.title || content !== kept.content;
    useEffect(() => {
        if (!autosaves || !typed || form.processing) return;
        const timer = window.setTimeout(async () => {
            setAutosaving(true);
            try {
                const response = await postJson(`/admin/entries/${entry.id}/autosave`, { title, content });
                if (response.ok) {
                    const saved = (await response.json()) as { into: 'draft' | 'copy'; updated: string };
                    setKept({ title, content });
                    if (saved.into === 'draft') {
                        form.setDefaults({ title, content });
                        setUpdated(saved.updated);
                    } else {
                        setAutosaved(saved.updated);
                    }
                }
            } finally {
                setAutosaving(false);
            }
        }, AUTOSAVE_DELAY);
        return () => window.clearTimeout(timer);
    }, [autosaves, typed, title, content, form.processing, entry.id]);
    useEffect(() => setUpdated(entry.updated), [entry.updated]);

    const save = (event: FormEvent) => {
        event.preventDefault();
        const sent = form.data;
        form.put(`/admin/entries/${entry.id}`, {
            preserveScroll: true,
            // A post saved with no category comes back in the site's default, so the checklist
            // takes the categories that were saved rather than the ones that were sent.
            onSuccess: (page) => {
                const { categories } = (page.props as unknown as Props).entry;
                form.setDefaults({ ...sent, categories });
                form.setData('categories', categories);
            },
        });
    };

    return (
        <AdminLayout title={`Edit ${noun}`} section={entry.kind === 'page' ? 'Pages' : 'Posts'}>
            <form onSubmit={save} className="flex flex-wrap items-start gap-6">
                <div className="min-w-0 flex-1 space-y-4">
                    {offered && (
                        <div className="flex flex-wrap items-center gap-3 rounded-sm border-l-4 border-amber-500 bg-amber-50 p-3 text-sm text-amber-900">
                            <p className="flex-1">
                                There is an autosave of this {noun.toLowerCase()} from {offered.saved} that is more
                                recent than the version below.
                            </p>
                            <button type="button" onClick={restore} className="font-medium underline">
                                Restore the autosave
                            </button>
                            <button type="button" onClick={() => setOffered(null)} aria-label="Dismiss this notice">
                                ×
                            </button>
                        </div>
                    )}
                    <input
                        value={form.data.title}
                        onChange={(event) => form.setData('title', event.target.value)}
                        placeholder="Add title"
                        aria-label="Title"
                        className="w-full rounded-sm border border-[#19140035] bg-white px-4 py-3 text-2xl font-medium focus:border-[#1b1b18] focus:outline-none"
                    />
                    <Editor
                        key={opened.version}
                        content={opened.content}
                        entry={entry.id}
                        canUpload={can_upload}
                        palette={palette}
                        onChange={(content) => form.setData('content', content)}
                    />
                </div>
                <aside className="w-72 shrink-0 space-y-4">
                    <Panel title="Publish">
                        <label className="block">
                            Status
                            <select
                                value={form.data.status}
                                onChange={(event) => form.setData('status', event.target.value)}
                                className="mt-1 block w-full rounded-sm border border-[#19140035] px-2 py-1.5"
                            >
                                {statuses.map((s) => (
                                    <option key={s.value} value={s.value}>
                                        {s.label}
                                    </option>
                                ))}
                            </select>
                        </label>
                        {form.errors.status && <p className="text-[#F53003]">{form.errors.status}</p>}
                        {autosaving ? (
                            <p className="text-[#706f6c]">{autosaves === 'draft' ? 'Saving draft…' : 'Autosaving…'}</p>
                        ) : (
                            updated && <p className="text-[#706f6c]">Last saved {updated}</p>
                        )}
                        {autosaved && !autosaving && form.isDirty && (
                            <p className="text-[#706f6c]">Autosaved {autosaved}</p>
                        )}
                        {entry.url && entry.status === 'publish' && (
                            <a href={entry.url} target="_blank" rel="noreferrer" className="block underline">
                                View {noun.toLowerCase()}
                            </a>
                        )}
                        {locked && <p className="rounded-sm bg-amber-50 p-2 text-amber-900">{locked}</p>}
                        <button
                            type="submit"
                            disabled={form.processing || locked !== null || !form.isDirty}
                            className="w-full rounded-sm bg-[#1b1b18] px-4 py-2 font-medium text-white hover:bg-black disabled:opacity-50"
                        >
                            {form.data.status === 'publish' ? 'Update' : 'Save'}
                        </button>
                    </Panel>
                    {entry.kind === 'post' && (
                        <>
                            <Panel title="Categories">
                                <Categories
                                    categories={allCategories}
                                    chosen={form.data.categories}
                                    onChange={(chosen) => form.setData('categories', chosen)}
                                />
                                {can_add_categories && (
                                    <AddCategory
                                        categories={allCategories}
                                        onAdded={(category) => {
                                            setAllCategories((all) => [...all, category]);
                                            form.setData('categories', [...form.data.categories, category.id]);
                                        }}
                                    />
                                )}
                            </Panel>
                            <Panel title="Tags">
                                <Tags tags={form.data.tags} onChange={(tags) => form.setData('tags', tags)} />
                                {form.errors.tags && <p className="text-[#F53003]">{form.errors.tags}</p>}
                            </Panel>
                        </>
                    )}
                    <Panel title="Featured image">
                        {featured ? (
                            <button
                                type="button"
                                onClick={() => setPicking(true)}
                                disabled={!can_upload}
                                aria-label="Replace featured image"
                                className="block w-full"
                            >
                                <img src={featured.url} alt={featured.alt} className="w-full rounded-sm" />
                            </button>
                        ) : (
                            can_upload && (
                                <button type="button" onClick={() => setPicking(true)} className="underline">
                                    Set featured image
                                </button>
                            )
                        )}
                        {featured && can_upload && (
                            <div className="flex gap-4">
                                <button type="button" onClick={() => setPicking(true)} className="underline">
                                    Replace
                                </button>
                                <button
                                    type="button"
                                    onClick={() => feature(null)}
                                    className="text-[#F53003] underline"
                                >
                                    Remove featured image
                                </button>
                            </div>
                        )}
                        {form.errors.featured_media_id && (
                            <p className="text-[#F53003]">{form.errors.featured_media_id}</p>
                        )}
                        {picking && (
                            <MediaPicker
                                entry={entry.id}
                                chosen={featured?.id ?? null}
                                error={errors.file}
                                onChoose={(item) => {
                                    feature({ id: item.media.id, url: item.url, alt: item.media.alt });
                                    setPicking(false);
                                }}
                                onClose={() => setPicking(false)}
                            />
                        )}
                    </Panel>
                    <Panel title="SEO">
                        <label className="block">
                            Title
                            <input
                                value={form.data.seo_title}
                                onChange={(event) => form.setData('seo_title', event.target.value)}
                                placeholder={seo_defaults.title ?? '%%title%% %%sep%% %%sitename%%'}
                                className={field}
                            />
                        </label>
                        <label className="block">
                            Meta description
                            <textarea
                                rows={3}
                                value={form.data.seo_description}
                                onChange={(event) => form.setData('seo_description', event.target.value)}
                                placeholder={seo_defaults.description ?? ''}
                                className={field}
                            />
                        </label>
                        <p className="text-xs text-[#706f6c]">
                            Leave these empty to use the site's defaults. Yoast's variables, such as %%title%% and
                            %%sep%%, are filled in on the page.
                        </p>
                        <label className="block">
                            Canonical URL
                            <input
                                type="url"
                                value={form.data.seo_canonical}
                                onChange={(event) => form.setData('seo_canonical', event.target.value)}
                                placeholder="This page's own URL"
                                className={field}
                            />
                        </label>
                        {form.errors.seo_canonical && <p className="text-[#F53003]">{form.errors.seo_canonical}</p>}
                        <label className="flex items-center gap-2">
                            <input
                                type="checkbox"
                                checked={form.data.seo_noindex}
                                onChange={(event) => form.setData('seo_noindex', event.target.checked)}
                            />
                            Hide from search engines
                        </label>
                    </Panel>
                </aside>
            </form>
        </AdminLayout>
    );
}

const field = 'mt-1 block w-full rounded-sm border border-[#19140035] px-2 py-1.5 font-normal';

function Panel({ title, children }: { title: string; children: ReactNode }) {
    return (
        <section className="space-y-3 rounded-sm border border-[#19140035] bg-white p-4 text-sm">
            <h2 className="font-medium">{title}</h2>
            {children}
        </section>
    );
}

/** WordPress's category checklist, with subcategories under their parents. */
function Categories({
    categories,
    chosen,
    onChange,
}: {
    categories: Props['categories'];
    chosen: number[];
    onChange: (chosen: number[]) => void;
}) {
    const ids = new Set(categories.map((c) => c.id));
    const parentOf = (c: Props['categories'][number]) =>
        c.parent_id !== null && ids.has(c.parent_id) ? c.parent_id : null;
    const tree = (parent: number | null, depth: number): { id: number; name: string; depth: number }[] =>
        depth > 10
            ? []
            : categories
                  .filter((c) => parentOf(c) === parent)
                  .flatMap((c) => [{ id: c.id, name: c.name, depth }, ...tree(c.id, depth + 1)]);
    if (categories.length === 0) {
        return <p className="text-[#706f6c]">The site has no categories.</p>;
    }
    return (
        <ul className="max-h-48 space-y-1 overflow-y-auto">
            {tree(null, 0).map((c) => (
                <li key={c.id} style={{ paddingLeft: `${c.depth * 1.25}rem` }}>
                    <label className="flex items-center gap-2">
                        <input
                            type="checkbox"
                            checked={chosen.includes(c.id)}
                            onChange={(event) =>
                                onChange(event.target.checked ? [...chosen, c.id] : chosen.filter((id) => id !== c.id))
                            }
                        />
                        {c.name}
                    </label>
                </li>
            ))}
        </ul>
    );
}

/**
 * WordPress's "+ Add New Category" form under the checklist: a name and an optional parent. The
 * category is created at once, as in WordPress, and comes back checked.
 */
function AddCategory({
    categories,
    onAdded,
}: {
    categories: Props['categories'];
    onAdded: (category: Props['categories'][number]) => void;
}) {
    const [open, setOpen] = useState(false);
    const [name, setName] = useState('');
    const [parent, setParent] = useState('');
    const [error, setError] = useState<string | null>(null);
    const [adding, setAdding] = useState(false);
    const add = async () => {
        if (!name.trim() || adding) return;
        setAdding(true);
        setError(null);
        try {
            const response = await postJson('/admin/categories', {
                name,
                parent_id: parent === '' ? null : Number(parent),
            });
            if (response.ok) {
                onAdded((await response.json()) as Props['categories'][number]);
                setName('');
                setParent('');
            } else {
                setError(await firstError(response, 'The category could not be added.'));
            }
        } finally {
            setAdding(false);
        }
    };
    if (!open) {
        return (
            <button type="button" onClick={() => setOpen(true)} className="underline">
                + Add New Category
            </button>
        );
    }
    return (
        <div className="space-y-2">
            <input
                value={name}
                onChange={(event) => setName(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === 'Enter') {
                        event.preventDefault();
                        void add();
                    }
                }}
                aria-label="New Category Name"
                placeholder="New Category Name"
                autoFocus
                className="block w-full rounded-sm border border-[#19140035] px-2 py-1.5"
            />
            <select
                value={parent}
                onChange={(event) => setParent(event.target.value)}
                aria-label="Parent Category"
                className="block w-full rounded-sm border border-[#19140035] px-2 py-1.5"
            >
                <option value="">— Parent Category —</option>
                {categories.map((c) => (
                    <option key={c.id} value={c.id}>
                        {c.name}
                    </option>
                ))}
            </select>
            {error && <p className="text-[#F53003]">{error}</p>}
            <button
                type="button"
                onClick={() => void add()}
                disabled={adding || !name.trim()}
                className="rounded-sm border border-[#19140035] px-3 py-1 hover:border-[#1b1b18] disabled:opacity-50"
            >
                Add New Category
            </button>
        </div>
    );
}

/** WordPress's tag box: type names separated by commas, and remove them one by one. */
function Tags({ tags, onChange }: { tags: string[]; onChange: (tags: string[]) => void }) {
    const [draft, setDraft] = useState('');
    const add = () => {
        const names = draft
            .split(',')
            .map((name) => name.trim())
            .filter((name) => name && !tags.some((tag) => tag.toLowerCase() === name.toLowerCase()));
        if (names.length > 0) {
            onChange([...tags, ...new Set(names)]);
        }
        setDraft('');
    };
    const keyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === 'Enter' || event.key === ',') {
            event.preventDefault();
            add();
        }
    };
    return (
        <>
            <div className="flex gap-2">
                <input
                    value={draft}
                    onChange={(event) => setDraft(event.target.value)}
                    onKeyDown={keyDown}
                    onBlur={add}
                    aria-label="Add tags"
                    placeholder="Separate tags with commas"
                    className="block w-full min-w-0 rounded-sm border border-[#19140035] px-2 py-1.5"
                />
                <button
                    type="button"
                    onClick={add}
                    className="rounded-sm border border-[#19140035] px-2 hover:border-[#1b1b18]"
                >
                    Add
                </button>
            </div>
            {tags.length > 0 && (
                <ul className="flex flex-wrap gap-1.5">
                    {tags.map((tag) => (
                        <li key={tag} className="flex items-center gap-1 rounded-sm bg-[#1b1b1810] py-0.5 pr-1 pl-2">
                            {tag}
                            <button
                                type="button"
                                onClick={() => onChange(tags.filter((t) => t !== tag))}
                                aria-label={`Remove ${tag}`}
                                className="px-1 text-[#706f6c] hover:text-[#F53003]"
                            >
                                ×
                            </button>
                        </li>
                    ))}
                </ul>
            )}
        </>
    );
}
