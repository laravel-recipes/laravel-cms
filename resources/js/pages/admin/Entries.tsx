import { Link, router } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';
import AdminLayout from '../../layouts/AdminLayout';

interface Row {
    entry: { id: number; title: string; status: string; author: string | null };
    /** The entry's public URL, when it's published. */
    url: string | null;
    date: string | null;
    /** Whether this user may edit it. */
    editable: boolean;
}

interface Props {
    kind: 'post' | 'page';
    entries: {
        data: Row[];
        total: number;
        last_page: number;
        links: { url: string | null; label: string; active: boolean }[];
    };
    counts: Record<string, number>;
    statuses: { value: string; label: string }[];
    /** The status shown, or empty for every status but trash. */
    status: string;
    search: string;
}

/** WordPress's Posts and Pages screens: status filters with counts, a title search and the list. */
export default function Entries({ kind, entries, counts, statuses, status, search }: Props) {
    const [terms, setTerms] = useState(search);
    const label = new Map(statuses.map((s) => [s.value, s.label]));
    const all = Object.entries(counts)
        .filter(([s]) => s !== 'trash')
        .reduce((sum, [, n]) => sum + n, 0);
    const tabs = [
        { value: '', label: 'All', count: all },
        ...statuses.filter((s) => (counts[s.value] ?? 0) > 0).map((s) => ({ ...s, count: counts[s.value] })),
    ];
    const href = (to: string) => `/admin/entries?kind=${kind}${to ? `&status=${to}` : ''}`;
    const find = (event: FormEvent) => {
        event.preventDefault();
        router.get('/admin/entries', { kind, status: status || undefined, search: terms || undefined });
    };

    return (
        <AdminLayout title={kind === 'page' ? 'Pages' : 'Posts'}>
            <div className="mb-4 flex flex-wrap items-center justify-between gap-4">
                <nav className="flex flex-wrap gap-3 text-sm" aria-label="Statuses">
                    {tabs.map((tab) => (
                        <Link
                            key={tab.value}
                            href={href(tab.value)}
                            className={tab.value === status ? 'font-medium' : 'text-[#706f6c] hover:text-[#1b1b18]'}
                        >
                            {tab.label} <span className="text-[#706f6c]">({tab.count})</span>
                        </Link>
                    ))}
                </nav>
                <form onSubmit={find} role="search" className="flex gap-2">
                    <input
                        type="search"
                        value={terms}
                        onChange={(event) => setTerms(event.target.value)}
                        aria-label={kind === 'page' ? 'Search pages' : 'Search posts'}
                        className="rounded-sm border border-[#19140035] px-3 py-1.5 text-sm focus:border-[#1b1b18] focus:outline-none"
                    />
                    <button
                        type="submit"
                        className="rounded-sm border border-[#19140035] px-3 py-1.5 text-sm hover:border-[#1b1b18]"
                    >
                        Search
                    </button>
                </form>
            </div>
            {entries.data.length === 0 ? (
                <p className="text-sm text-[#706f6c]">Nothing here.</p>
            ) : (
                <table className="w-full text-left text-sm">
                    <thead className="border-b border-[#19140035] text-[#706f6c]">
                        <tr>
                            <th className="py-2 font-medium">Title</th>
                            <th className="py-2 font-medium">Author</th>
                            <th className="py-2 font-medium">Date</th>
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-[#19140020]">
                        {entries.data.map(({ entry, url, date, editable }) => (
                            <tr key={entry.id}>
                                <td className="py-3 pr-4">
                                    {editable ? (
                                        <Link
                                            href={`/admin/entries/${entry.id}/edit`}
                                            className="font-medium hover:underline"
                                        >
                                            {entry.title || '(no title)'}
                                        </Link>
                                    ) : (
                                        <span className="font-medium">{entry.title || '(no title)'}</span>
                                    )}
                                    {entry.status !== 'publish' && (
                                        <span className="text-[#706f6c]">
                                            {' '}
                                            — {label.get(entry.status) ?? entry.status}
                                        </span>
                                    )}
                                    {url && (
                                        <a
                                            href={url}
                                            target="_blank"
                                            rel="noreferrer"
                                            className="ml-3 text-xs text-[#706f6c] hover:underline"
                                        >
                                            View
                                        </a>
                                    )}
                                </td>
                                <td className="py-3 pr-4 text-[#706f6c]">{entry.author ?? '—'}</td>
                                <td className="py-3 text-[#706f6c]">{date ?? '—'}</td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            )}
            {entries.last_page > 1 && (
                <nav className="mt-4 flex gap-3 text-sm" aria-label="Pages">
                    {entries.links.map((link, index) =>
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
