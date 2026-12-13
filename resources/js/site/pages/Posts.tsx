import SiteLayout from '../layouts/SiteLayout';
import type { PostsProps } from '../types';

export default function Posts({ head, site, posts, archive, newer, older }: PostsProps) {
    return (
        <SiteLayout head={head} site={site}>
            {archive && (
                <header className="archive-header">
                    <h1>
                        {archive.label}: <span>{archive.name}</span>
                    </h1>
                    {archive.description && (
                        <div
                            className="archive-description"
                            dangerouslySetInnerHTML={{ __html: archive.description }}
                        />
                    )}
                </header>
            )}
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
            {(newer || older) && (
                <nav className="pagination" aria-label="Posts">
                    {newer && (
                        <a className="newer" href={newer}>
                            Newer posts
                        </a>
                    )}
                    {older && (
                        <a className="older" href={older}>
                            Older posts
                        </a>
                    )}
                </nav>
            )}
        </SiteLayout>
    );
}
