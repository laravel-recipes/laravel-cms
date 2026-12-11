import SiteLayout from '../layouts/SiteLayout';
import type { NotFoundProps } from '../types';

export default function NotFound({ head, site }: NotFoundProps) {
    return (
        <SiteLayout head={head} site={site}>
            <h1 className="entry-title">Page not found</h1>
            <p>
                The page you were looking for isn't here. Try the <a href="/">home page</a>.
            </p>
        </SiteLayout>
    );
}
