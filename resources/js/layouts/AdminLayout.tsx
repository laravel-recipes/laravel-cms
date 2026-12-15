import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

/** What the signed-in user may do, as WordPress's capabilities of the same names. */
interface Can {
    moderate_comments: boolean;
    manage_categories: boolean;
    upload_files: boolean;
}

/**
 * The admin's screens, in WordPress's order, each shown only to users who may open it. Users
 * and Settings come later.
 */
const menu: { label: string; href: string; match: RegExp; sub?: true; needs?: keyof Can }[] = [
    { label: 'Dashboard', href: '/admin', match: /^\/admin\/?$/ },
    { label: 'Posts', href: '/admin/entries?kind=post', match: /^\/admin\/entries(?!.*kind=page)/ },
    {
        label: 'Categories',
        href: '/admin/categories',
        match: /^\/admin\/categories/,
        sub: true,
        needs: 'manage_categories',
    },
    { label: 'Media', href: '/admin/media', match: /^\/admin\/media/, needs: 'upload_files' },
    { label: 'Pages', href: '/admin/entries?kind=page', match: /^\/admin\/entries.*kind=page/ },
    { label: 'Comments', href: '/admin/comments', match: /^\/admin\/comments/, needs: 'moderate_comments' },
];

/** The admin's frame: WordPress's left menu, the screen's title and its flash message. */
export default function AdminLayout({
    title,
    actions,
    section,
    children,
}: {
    title: string;
    /** Buttons beside the title, such as Add New. */
    actions?: ReactNode;
    /** Which menu item to mark, when the URL doesn't say, such as on an edit screen. */
    section?: string;
    children: ReactNode;
}) {
    const { url, props } = usePage<{ name: string; status?: string; can: Can | null }>();
    return (
        <>
            <Head title={title} />
            <div className="flex min-h-screen bg-[#FDFDFC] text-[#1b1b18]">
                <nav className="w-48 shrink-0 bg-[#1b1b18] px-3 py-5 text-sm text-white/80" aria-label="Admin">
                    <Link href="/admin" className="mb-6 block px-2 font-medium text-white">
                        {props.name}
                    </Link>
                    <ul className="space-y-1">
                        {menu
                            .filter((item) => !item.needs || props.can?.[item.needs])
                            .map((item) => {
                                const current = section ? section === item.label : item.match.test(url);
                                return (
                                    <li key={item.label}>
                                        <Link
                                            href={item.href}
                                            aria-current={current ? 'page' : undefined}
                                            className={`block rounded-sm py-1.5 ${item.sub ? 'pr-2 pl-5 text-xs' : 'px-2'} ${current ? 'bg-white/15 text-white' : 'hover:bg-white/10 hover:text-white'}`}
                                        >
                                            {item.label}
                                        </Link>
                                    </li>
                                );
                            })}
                    </ul>
                    <Link
                        href="/admin/logout"
                        method="post"
                        as="button"
                        className="mt-8 block w-full rounded-sm px-2 py-1.5 text-left hover:bg-white/10 hover:text-white"
                    >
                        Log out
                    </Link>
                </nav>
                <main className="min-w-0 flex-1 px-8 py-8">
                    <header className="mb-6 flex items-center gap-4">
                        <h1 className="text-xl font-medium">{title}</h1>
                        {actions}
                    </header>
                    {props.status && <p className="mb-4 text-sm text-green-700">{props.status}</p>}
                    {children}
                </main>
            </div>
        </>
    );
}
