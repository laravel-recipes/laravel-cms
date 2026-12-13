import { Head, Link, router, usePage } from '@inertiajs/react';

type Status = 'approved' | 'pending' | 'spam' | 'trash';

interface Row {
    comment: {
        id: number;
        parent_id: number | null;
        entry_title: string | null;
        author_name: string;
        author_email: string;
        author_url: string;
        content: string;
        status: Status;
    };
    /** The entry's public URL, when it has one. */
    url: string | null;
    date: string | null;
}

interface Props {
    comments: {
        data: Row[];
        total: number;
        links: { url: string | null; label: string; active: boolean }[];
        last_page: number;
    };
    counts: Partial<Record<Status, number>>;
    /** The status shown, or empty for approved and pending comments together. */
    status: string;
}

const tabs: { status: string; label: string }[] = [
    { status: '', label: 'All' },
    { status: 'pending', label: 'Pending' },
    { status: 'approved', label: 'Approved' },
    { status: 'spam', label: 'Spam' },
    { status: 'trash', label: 'Trash' },
];

/** The actions each status offers, as on WordPress's Comments screen. */
const actions: Record<Status, { to: Status; label: string }[]> = {
    pending: [
        { to: 'approved', label: 'Approve' },
        { to: 'spam', label: 'Spam' },
        { to: 'trash', label: 'Trash' },
    ],
    approved: [
        { to: 'pending', label: 'Unapprove' },
        { to: 'spam', label: 'Spam' },
        { to: 'trash', label: 'Trash' },
    ],
    spam: [{ to: 'pending', label: 'Not spam' }],
    trash: [{ to: 'pending', label: 'Restore' }],
};

export default function Comments({ comments, counts, status }: Props) {
    const flash = usePage<{ status?: string }>().props.status;
    const count = (tab: string) =>
        tab === '' ? (counts.approved ?? 0) + (counts.pending ?? 0) : (counts[tab as Status] ?? 0);
    const moderate = (id: number, to: Status) =>
        router.post(`/admin/comments/${id}`, { status: to }, { preserveScroll: true });
    const destroy = (id: number) => router.delete(`/admin/comments/${id}`, { preserveScroll: true });

    return (
        <>
            <Head title="Comments" />
            <div className="min-h-screen bg-[#FDFDFC] px-6 py-10 text-[#1b1b18]">
                <main className="mx-auto max-w-3xl space-y-6">
                    <header className="flex items-baseline justify-between">
                        <h1 className="text-xl font-medium">Comments</h1>
                        <Link href="/admin" className="text-sm text-[#706f6c] hover:text-[#1b1b18]">
                            Back to the admin
                        </Link>
                    </header>
                    <nav className="flex flex-wrap gap-4 border-b border-[#19140035] text-sm" aria-label="Statuses">
                        {tabs.map((tab) => (
                            <Link
                                key={tab.status}
                                href={tab.status ? `/admin/comments?status=${tab.status}` : '/admin/comments'}
                                className={`-mb-px border-b-2 pb-2 ${
                                    tab.status === status
                                        ? 'border-[#1b1b18] font-medium'
                                        : 'border-transparent text-[#706f6c] hover:text-[#1b1b18]'
                                }`}
                            >
                                {tab.label} <span className="text-[#706f6c]">({count(tab.status)})</span>
                            </Link>
                        ))}
                    </nav>
                    {flash && <p className="text-sm text-green-700">{flash}</p>}
                    {comments.data.length === 0 ? (
                        <p className="text-sm text-[#706f6c]">No comments here.</p>
                    ) : (
                        <ul className="divide-y divide-[#19140020]">
                            {comments.data.map(({ comment, url, date }) => (
                                <li
                                    key={comment.id}
                                    className={`space-y-2 py-4 ${comment.status === 'pending' ? '-mx-3 bg-amber-50 px-3' : ''}`}
                                >
                                    <p className="text-sm">
                                        <span className="font-medium">{comment.author_name || 'Anonymous'}</span>
                                        {comment.author_email && (
                                            <span className="text-[#706f6c]"> · {comment.author_email}</span>
                                        )}
                                        {comment.author_url && (
                                            <span className="text-[#706f6c]"> · {comment.author_url}</span>
                                        )}
                                    </p>
                                    <p className="text-xs text-[#706f6c]">
                                        {comment.status === 'pending' && (
                                            <span className="mr-2 rounded-sm bg-amber-200 px-1.5 py-0.5 text-amber-900">
                                                Pending
                                            </span>
                                        )}
                                        {comment.parent_id ? 'Reply on ' : 'On '}
                                        {url ? (
                                            <a
                                                href={url}
                                                className="underline hover:text-[#1b1b18]"
                                                target="_blank"
                                                rel="noreferrer"
                                            >
                                                {comment.entry_title}
                                            </a>
                                        ) : (
                                            (comment.entry_title ?? 'a deleted entry')
                                        )}
                                        {date && ` · ${date}`}
                                    </p>
                                    <p className="text-sm whitespace-pre-line">{comment.content}</p>
                                    <div className="flex gap-3 text-sm">
                                        {actions[comment.status].map((action) => (
                                            <button
                                                key={action.to}
                                                type="button"
                                                onClick={() => moderate(comment.id, action.to)}
                                                className={
                                                    action.to === 'approved'
                                                        ? 'font-medium text-green-700 hover:underline'
                                                        : 'text-[#706f6c] hover:text-[#1b1b18] hover:underline'
                                                }
                                            >
                                                {action.label}
                                            </button>
                                        ))}
                                        {(comment.status === 'spam' || comment.status === 'trash') && (
                                            <button
                                                type="button"
                                                onClick={() => destroy(comment.id)}
                                                className="text-[#F53003] hover:underline"
                                            >
                                                Delete permanently
                                            </button>
                                        )}
                                    </div>
                                </li>
                            ))}
                        </ul>
                    )}
                    {comments.last_page > 1 && (
                        <nav className="flex gap-3 text-sm" aria-label="Pages">
                            {comments.links.map((link, index) =>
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
                </main>
            </div>
        </>
    );
}
