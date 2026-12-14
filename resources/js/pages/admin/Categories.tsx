import { Link, router } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';
import { firstError, postJson } from '../../admin/json';
import AdminLayout from '../../layouts/AdminLayout';

export interface Category {
    id: number;
    name: string;
    slug: string;
    description: string;
    parent_id: number | null;
}

interface Props {
    categories: (Category & { count: number })[];
    /** Each category's archive URL, for those with published posts. */
    urls: Record<string, string>;
    /** The category posts saved with none go in, which can't be deleted. */
    default_category: number | null;
    /** Why changes are turned off, such as while WordPress still owns the content. */
    locked: string | null;
}

/** Categories in WordPress's order: each followed by its subcategories, with their depth. */
export function nested<T extends Category>(categories: T[]): (T & { depth: number })[] {
    const ids = new Set(categories.map((c) => c.id));
    const parentOf = (c: T) => (c.parent_id !== null && ids.has(c.parent_id) ? c.parent_id : null);
    const tree = (parent: number | null, depth: number): (T & { depth: number })[] =>
        depth > 10
            ? []
            : categories
                  .filter((c) => parentOf(c) === parent)
                  .flatMap((c) => [{ ...c, depth }, ...tree(c.id, depth + 1)]);
    return tree(null, 0);
}

export const confirmDelete = () =>
    window.confirm(
        "You are about to permanently delete these items from your site.\nThis action cannot be undone.\n 'Cancel' to stop, 'OK' to delete.",
    );

/** WordPress's Categories screen: Add New Category beside the list of categories. */
export default function Categories({ categories, urls, default_category, locked }: Props) {
    const [search, setSearch] = useState('');
    const terms = search.trim().toLowerCase();
    // As in WordPress, a search lists matches flat, by name or slug.
    const shown = terms
        ? categories
              .filter((c) => c.name.toLowerCase().includes(terms) || c.slug.includes(terms))
              .map((c) => ({ ...c, depth: 0 }))
        : nested(categories);
    const destroy = (id: number) => {
        if (confirmDelete()) router.delete(`/admin/categories/${id}`, { preserveScroll: true });
    };

    return (
        <AdminLayout title="Categories">
            {locked && <p className="mb-4 max-w-3xl rounded-sm bg-amber-50 p-2 text-sm text-amber-900">{locked}</p>}
            <div className="flex flex-wrap items-start gap-8">
                {locked === null && <AddCategory categories={categories} />}
                <div className="min-w-0 flex-1 space-y-3 text-sm">
                    <input
                        type="search"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        aria-label="Search Categories"
                        placeholder="Search Categories"
                        className="block w-64 rounded-sm border border-[#19140035] px-2 py-1.5"
                    />
                    <table className="w-full border-collapse text-left">
                        <thead>
                            <tr className="border-b border-[#19140035] text-[#706f6c]">
                                <th className="py-2 pr-4 font-medium">Name</th>
                                <th className="py-2 pr-4 font-medium">Description</th>
                                <th className="py-2 pr-4 font-medium">Slug</th>
                                <th className="py-2 text-right font-medium">Count</th>
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[#19140020]">
                            {shown.length === 0 && (
                                <tr>
                                    <td colSpan={4} className="py-3 text-[#706f6c]">
                                        No categories found.
                                    </td>
                                </tr>
                            )}
                            {shown.map((c) => (
                                <tr key={c.id} className="group align-top">
                                    <td className="py-2 pr-4">
                                        <Link
                                            href={`/admin/categories/${c.id}/edit`}
                                            className="font-medium hover:underline"
                                        >
                                            {'— '.repeat(c.depth)}
                                            {c.name}
                                        </Link>
                                        <div className="mt-1 flex gap-3 text-xs text-[#706f6c]">
                                            <Link
                                                href={`/admin/categories/${c.id}/edit`}
                                                className="hover:text-[#1b1b18]"
                                            >
                                                Edit
                                            </Link>
                                            {locked === null && c.id !== default_category && (
                                                <button
                                                    type="button"
                                                    onClick={() => destroy(c.id)}
                                                    className="text-[#F53003] hover:underline"
                                                >
                                                    Delete
                                                </button>
                                            )}
                                            {urls[c.id] && (
                                                <a
                                                    href={urls[c.id]}
                                                    target="_blank"
                                                    rel="noreferrer"
                                                    className="hover:text-[#1b1b18]"
                                                >
                                                    View
                                                </a>
                                            )}
                                        </div>
                                    </td>
                                    <td className="max-w-xs py-2 pr-4 text-[#706f6c]">{c.description}</td>
                                    <td className="py-2 pr-4 text-[#706f6c]">{c.slug}</td>
                                    <td className="py-2 text-right">{c.count}</td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                    {default_category !== null && (
                        <p className="text-xs text-[#706f6c]">
                            Deleting a category does not delete the posts in that category. Instead, posts that were
                            only assigned to the deleted category are set to the default category{' '}
                            {categories.find((c) => c.id === default_category)?.name}. The default category cannot be
                            deleted.
                        </p>
                    )}
                </div>
            </div>
        </AdminLayout>
    );
}

const field = 'mt-1 block w-full rounded-sm border border-[#19140035] px-2 py-1.5 font-normal';

/** WordPress's Add New Category form: name, slug, parent and description. */
function AddCategory({ categories }: { categories: Category[] }) {
    const empty = { name: '', slug: '', parent: '', description: '' };
    const [data, setData] = useState(empty);
    const [error, setError] = useState<string | null>(null);
    const [adding, setAdding] = useState(false);
    const set = (key: keyof typeof empty) => (event: { target: { value: string } }) =>
        setData({ ...data, [key]: event.target.value });
    const add = async (event: FormEvent) => {
        event.preventDefault();
        setAdding(true);
        setError(null);
        try {
            const response = await postJson('/admin/categories', {
                name: data.name,
                slug: data.slug,
                parent_id: data.parent === '' ? null : Number(data.parent),
                description: data.description,
            });
            if (response.ok) {
                setData(empty);
                router.reload({ only: ['categories', 'urls'] });
            } else {
                setError(await firstError(response, 'The category could not be added.'));
            }
        } finally {
            setAdding(false);
        }
    };
    return (
        <form onSubmit={add} className="w-72 shrink-0 space-y-3 text-sm">
            <h2 className="font-medium">Add New Category</h2>
            <label className="block font-medium">
                Name
                <input value={data.name} onChange={set('name')} required className={field} />
            </label>
            <label className="block font-medium">
                Slug
                <input value={data.slug} onChange={set('slug')} className={field} />
            </label>
            <label className="block font-medium">
                Parent Category
                <select value={data.parent} onChange={set('parent')} className={field}>
                    <option value="">None</option>
                    {nested(categories).map((c) => (
                        <option key={c.id} value={c.id}>
                            {'\u00a0\u00a0\u00a0'.repeat(c.depth)}
                            {c.name}
                        </option>
                    ))}
                </select>
            </label>
            <label className="block font-medium">
                Description
                <textarea value={data.description} onChange={set('description')} rows={4} className={field} />
            </label>
            {error && <p className="text-[#F53003]">{error}</p>}
            <button
                type="submit"
                disabled={adding || !data.name.trim()}
                className="rounded-sm bg-[#1b1b18] px-4 py-2 font-medium text-white hover:bg-black disabled:opacity-50"
            >
                Add New Category
            </button>
        </form>
    );
}
