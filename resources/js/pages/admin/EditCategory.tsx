import { Link, router, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';
import AdminLayout from '../../layouts/AdminLayout';
import { type Category, confirmDelete, nested } from './Categories';

interface Props {
    category: Category;
    /** The categories it can go under: all but itself and those under it. */
    parents: Category[];
    is_default: boolean;
    locked: string | null;
}

const field = 'mt-1 block w-full rounded-sm border border-[#19140035] px-2 py-1.5 font-normal';

/** WordPress's Edit Category screen. */
export default function EditCategory({ category, parents, is_default, locked }: Props) {
    const { errors } = usePage<{ errors: Record<string, string> }>().props;
    const form = useForm({
        name: category.name,
        slug: category.slug,
        parent_id: category.parent_id === null ? '' : String(category.parent_id),
        description: category.description,
    });
    const save = (event: FormEvent) => {
        event.preventDefault();
        form.put(`/admin/categories/${category.id}`, { preserveScroll: true });
    };
    const destroy = () => {
        if (confirmDelete()) router.delete(`/admin/categories/${category.id}`);
    };
    const hint = 'mt-1 text-xs font-normal text-[#706f6c]';
    const error = (message?: string) => message && <p className="mt-1 font-normal text-[#F53003]">{message}</p>;

    return (
        <AdminLayout title="Edit Category" section="Categories">
            <form onSubmit={save} className="max-w-xl space-y-4 text-sm">
                <Link href="/admin/categories" className="text-[#706f6c] hover:text-[#1b1b18]">
                    ← Back to Categories
                </Link>
                {locked && <p className="rounded-sm bg-amber-50 p-2 text-amber-900">{locked}</p>}
                <label className="block font-medium">
                    Name
                    <input
                        value={form.data.name}
                        onChange={(e) => form.setData('name', e.target.value)}
                        className={field}
                    />
                    {error(form.errors.name)}
                    <p className={hint}>The name is how it appears on your site.</p>
                </label>
                <label className="block font-medium">
                    Slug
                    <input
                        value={form.data.slug}
                        onChange={(e) => form.setData('slug', e.target.value)}
                        className={field}
                    />
                    {error(form.errors.slug)}
                    <p className={hint}>
                        The “slug” is the URL-friendly version of the name. It is usually all lowercase and contains
                        only letters, numbers, and hyphens.
                    </p>
                </label>
                <label className="block font-medium">
                    Parent Category
                    <select
                        value={form.data.parent_id}
                        onChange={(e) => form.setData('parent_id', e.target.value)}
                        className={field}
                    >
                        <option value="">None</option>
                        {nested(parents).map((c) => (
                            <option key={c.id} value={c.id}>
                                {'\u00a0\u00a0\u00a0'.repeat(c.depth)}
                                {c.name}
                            </option>
                        ))}
                    </select>
                    {error(form.errors.parent_id)}
                </label>
                <label className="block font-medium">
                    Description
                    <textarea
                        value={form.data.description}
                        onChange={(e) => form.setData('description', e.target.value)}
                        rows={5}
                        className={field}
                    />
                    <p className={hint}>
                        The description is not prominent by default; however, some themes may show it.
                    </p>
                </label>
                {error(errors.category)}
                <div className="flex items-center gap-4">
                    <button
                        type="submit"
                        disabled={form.processing || locked !== null || !form.isDirty}
                        className="rounded-sm bg-[#1b1b18] px-4 py-2 font-medium text-white hover:bg-black disabled:opacity-50"
                    >
                        Update
                    </button>
                    {locked === null && !is_default && (
                        <button type="button" onClick={destroy} className="text-[#F53003] hover:underline">
                            Delete
                        </button>
                    )}
                </div>
            </form>
        </AdminLayout>
    );
}
