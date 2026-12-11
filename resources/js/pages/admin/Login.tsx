import { Head, Link, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

export default function Login() {
    const { status } = usePage<{ status?: string }>().props;
    const form = useForm({ email: '', password: '', remember: false });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/admin/login', { onFinish: () => form.reset('password') });
    }

    return (
        <>
            <Head title="Log in" />
            <div className="flex min-h-screen items-center justify-center bg-[#FDFDFC] px-6 text-[#1b1b18]">
                <form onSubmit={submit} className="w-full max-w-sm space-y-5">
                    <div>
                        <h1 className="text-xl font-medium">Log in</h1>
                        <p className="mt-1 text-sm text-[#706f6c]">
                            Use the email and password you had on the WordPress site.
                        </p>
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
                    <label className="block text-sm font-medium">
                        Password
                        <input
                            type="password"
                            autoComplete="current-password"
                            required
                            value={form.data.password}
                            onChange={(event) => form.setData('password', event.target.value)}
                            className="mt-1 block w-full rounded-sm border border-[#19140035] px-3 py-2 font-normal focus:border-[#1b1b18] focus:outline-none"
                        />
                    </label>
                    <label className="flex items-center gap-2 text-sm">
                        <input
                            type="checkbox"
                            checked={form.data.remember}
                            onChange={(event) => form.setData('remember', event.target.checked)}
                        />
                        Remember me
                    </label>
                    <button
                        type="submit"
                        disabled={form.processing}
                        className="w-full rounded-sm bg-[#1b1b18] px-4 py-2 text-sm font-medium text-white hover:bg-black disabled:opacity-50"
                    >
                        Log in
                    </button>
                    <Link href="/admin/forgot-password" className="block text-center text-sm text-[#706f6c] underline">
                        Forgot your password?
                    </Link>
                </form>
            </div>
        </>
    );
}
