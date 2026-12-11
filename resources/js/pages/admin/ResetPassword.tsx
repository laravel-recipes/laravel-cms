import { Head, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

interface Props {
    token: string;
    email: string;
}

export default function ResetPassword({ token, email }: Props) {
    const form = useForm({ token, email, password: '', password_confirmation: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/admin/reset-password', { onFinish: () => form.reset('password', 'password_confirmation') });
    }

    const input =
        'mt-1 block w-full rounded-sm border border-[#19140035] px-3 py-2 font-normal focus:border-[#1b1b18] focus:outline-none';

    return (
        <>
            <Head title="Set a new password" />
            <div className="flex min-h-screen items-center justify-center bg-[#FDFDFC] px-6 text-[#1b1b18]">
                <form onSubmit={submit} className="w-full max-w-sm space-y-5">
                    <h1 className="text-xl font-medium">Set a new password</h1>
                    <label className="block text-sm font-medium">
                        Email
                        <input
                            type="email"
                            autoComplete="username"
                            readOnly
                            value={form.data.email}
                            className={`${input} bg-[#f5f5f3]`}
                        />
                    </label>
                    {form.errors.email && <p className="-mt-3 text-sm text-[#F53003]">{form.errors.email}</p>}
                    <label className="block text-sm font-medium">
                        New password
                        <input
                            type="password"
                            autoComplete="new-password"
                            autoFocus
                            required
                            value={form.data.password}
                            onChange={(event) => form.setData('password', event.target.value)}
                            className={input}
                        />
                    </label>
                    {form.errors.password && <p className="-mt-3 text-sm text-[#F53003]">{form.errors.password}</p>}
                    <label className="block text-sm font-medium">
                        Confirm new password
                        <input
                            type="password"
                            autoComplete="new-password"
                            required
                            value={form.data.password_confirmation}
                            onChange={(event) => form.setData('password_confirmation', event.target.value)}
                            className={input}
                        />
                    </label>
                    <button
                        type="submit"
                        disabled={form.processing}
                        className="w-full rounded-sm bg-[#1b1b18] px-4 py-2 text-sm font-medium text-white hover:bg-black disabled:opacity-50"
                    >
                        Save password
                    </button>
                </form>
            </div>
        </>
    );
}
