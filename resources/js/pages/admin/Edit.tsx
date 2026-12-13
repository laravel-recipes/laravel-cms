import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';
import Editor from '../../admin/editor/Editor';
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
    };
    /** The statuses this user may give it. */
    statuses: { value: string; label: string }[];
    /** Why saving is turned off, such as while WordPress still owns the content. */
    locked: string | null;
}

/** WordPress's edit screen: the title and editor in the middle, and Publish in the sidebar. */
export default function Edit({ entry, statuses, locked }: Props) {
    const form = useForm({ title: entry.title, content: entry.content, status: entry.status });
    const noun = entry.kind === 'page' ? 'Page' : 'Post';
    const save = (event: FormEvent) => {
        event.preventDefault();
        form.put(`/admin/entries/${entry.id}`, { preserveScroll: true });
    };

    return (
        <AdminLayout title={`Edit ${noun}`} section={entry.kind === 'page' ? 'Pages' : 'Posts'}>
            <form onSubmit={save} className="flex flex-wrap items-start gap-6">
                <div className="min-w-0 flex-1 space-y-4">
                    <input
                        value={form.data.title}
                        onChange={(event) => form.setData('title', event.target.value)}
                        placeholder="Add title"
                        aria-label="Title"
                        className="w-full rounded-sm border border-[#19140035] bg-white px-4 py-3 text-2xl font-medium focus:border-[#1b1b18] focus:outline-none"
                    />
                    <Editor content={entry.content} onChange={(content) => form.setData('content', content)} />
                </div>
                <aside className="w-64 shrink-0 space-y-4 rounded-sm border border-[#19140035] bg-white p-4 text-sm">
                    <h2 className="font-medium">Publish</h2>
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
                    {entry.updated && <p className="text-[#706f6c]">Last saved {entry.updated}</p>}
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
                </aside>
            </form>
        </AdminLayout>
    );
}
