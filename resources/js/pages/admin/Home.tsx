import { Head, Link } from '@inertiajs/react';

interface Props {
    name: string;
    role: string;
    /** Comments waiting for moderation, for those who moderate them. */
    pending: number | null;
}

export default function Home({ name, role, pending }: Props) {
    return (
        <>
            <Head title="Admin" />
            <div className="flex min-h-screen items-center justify-center bg-[#FDFDFC] px-6 text-[#1b1b18]">
                <main className="w-full max-w-sm space-y-4">
                    <h1 className="text-xl font-medium">Hello, {name}</h1>
                    <p className="text-sm text-[#706f6c]">
                        You're logged in as {/^[aeiou]/.test(role) ? 'an' : 'a'} {role}.
                    </p>
                    <p className="text-sm">
                        <Link href="/admin/entries?kind=post" className="font-medium underline">
                            Posts
                        </Link>{' '}
                        ·{' '}
                        <Link href="/admin/entries?kind=page" className="font-medium underline">
                            Pages
                        </Link>
                    </p>
                    {pending !== null && (
                        <p className="text-sm">
                            <Link href="/admin/comments" className="font-medium underline">
                                Comments
                            </Link>
                            {pending > 0 && <span className="text-[#706f6c]"> · {pending} waiting for approval</span>}
                        </p>
                    )}
                    <Link
                        href="/admin/logout"
                        method="post"
                        as="button"
                        className="rounded-sm border border-[#19140035] px-4 py-2 text-sm font-medium hover:border-[#1b1b18]"
                    >
                        Log out
                    </Link>
                </main>
            </div>
        </>
    );
}
