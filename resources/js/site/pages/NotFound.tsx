import SearchForm from '../components/SearchForm';
import SiteLayout from '../layouts/SiteLayout';
import type { BlockData, NotFoundProps } from '../types';

/** The page for URLs with nothing on them, with the latest posts to go on to. */
export default function NotFound({ head, site, data }: NotFoundProps & { data: BlockData }) {
    const latest = data.posts.slice(0, 5);
    return (
        <SiteLayout head={head} site={site}>
            <h1 className="entry-title">Page not found</h1>
            <p>
                The page you were looking for isn't here. Try the <a href="/">home page</a>.
            </p>
            <SearchForm />
            {latest.length > 0 && (
                <section className="recent-posts">
                    <h2>Latest posts</h2>
                    <ul>
                        {latest.map((post) => (
                            <li key={post.id}>
                                <a href={post.url}>{post.title}</a>
                            </li>
                        ))}
                    </ul>
                </section>
            )}
        </SiteLayout>
    );
}
