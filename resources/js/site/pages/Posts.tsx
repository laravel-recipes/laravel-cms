import SiteLayout from '../layouts/SiteLayout';
import type { PostsProps } from '../types';

export default function Posts({ head, site, posts }: PostsProps) {
    return (
        <SiteLayout head={head} site={site}>
            {posts.length === 0 && <p>Nothing has been published yet.</p>}
            {posts.map((post) => (
                <article className="entry-summary" key={post.url}>
                    <h2>
                        <a href={post.url}>{post.title}</a>
                    </h2>
                    {post.date && (
                        <p className="entry-date">
                            <time>{post.date}</time>
                        </p>
                    )}
                </article>
            ))}
        </SiteLayout>
    );
}
