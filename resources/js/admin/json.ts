/** Posts JSON to an admin route with the CSRF token Laravel keeps in the `XSRF-TOKEN` cookie. */
export function postJson(url: string, body: unknown) {
    const token = document.cookie.match(/(?:^|; )XSRF-TOKEN=([^;]*)/)?.[1];
    return fetch(url, {
        method: 'POST',
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}),
        },
        body: JSON.stringify(body),
    });
}

/** The first validation message in a failed JSON response, or `fallback`. */
export async function firstError(response: Response, fallback: string) {
    const body = (await response.json().catch(() => ({}))) as { errors?: Record<string, string[] | string> };
    const first = Object.values(body.errors ?? {})[0];
    return (Array.isArray(first) ? first[0] : first) ?? fallback;
}
