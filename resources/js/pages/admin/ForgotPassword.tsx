import { Head, Link, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

export default function ForgotPassword() {
    const { status } = usePage<{ status?: string }>().props;
    const form = useForm({ email: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/admin/forgot-password');
    }

    return (
        <>
            <Head title="Reset your password" />
            <div className="flex min-h-screen items-center justify-center bg-[#FDFDFC] px-6 text-[#1b1b18]">
                <form onSubmit={submit} className="w-full max-w-sm space-y-5">
                    <div>
                        <h1 className="text-xl font-medium">Reset your password</h1>
                        <p className="mt-1 text-sm text-[#706f6c]">We'll email you a link to set a new password.</p>
                    </div>
                    {status && <p className="text-sm text-green-700">{status}</p>}
                    <label className="block text-sm font-medium">
                        Email
                        <input
                            type="email"
                            autoComplete="username"
                            autoFocus
                            required
                            value={form.data.email}
                            onChange={(event) => form.setData('email', event.target.value)}
                            className="mt-1 block w-full rounded-sm border border-[#19140035] px-3 py-2 font-normal focus:border-[#1b1b18] focus:outline-none"
                        />
                    </label>
                    {form.errors.email && <p className="-mt-3 text-sm text-[#F53003]">{form.errors.email}</p>}
                    <button
                        type="submit"
                        disabled={form.processing}
                        className="w-full rounded-sm bg-[#1b1b18] px-4 py-2 text-sm font-medium text-white hover:bg-black disabled:opacity-50"
                    >
                        Email me a reset link
                    </button>
                    <Link href="/admin/login" className="block text-center text-sm text-[#706f6c] underline">
                        Back to log in
                    </Link>
                </form>
            </div>
        </>
    );
}
