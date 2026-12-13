import { excerpt } from '../blocks/query';
import SiteLayout from '../layouts/SiteLayout';
import type { ArchiveLayoutProps, Listed } from '../types';

/**
 * A list of posts: the front page or posts page when they show the latest posts,
 * and category, tag and date archives, one page at a time.
 */
export default function Archive({ head, site, posts, archive, newer, older }: ArchiveLayoutProps) {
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
                <Summary post={post} key={post.id} />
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

/** A post in a list: its image, title, date and excerpt. */
export function Summary({ post }: { post: Listed }) {
    return (
        <article className={`entry-summary${post.featured ? ' has-image' : ''}`}>
            {post.featured && (
                <a className="entry-image" href={post.url} tabIndex={-1} aria-hidden="true">
                    <img
                        src={post.featured.url}
                        srcSet={post.featured.srcset ?? undefined}
                        // As wide as the summary's image column, or the screen on phones.
                        sizes={post.featured.srcset ? '(max-width: 600px) 100vw, 200px' : undefined}
                        alt=""
                        width={post.featured.width ?? undefined}
                        height={post.featured.height ?? undefined}
                        loading="lazy"
                    />
                </a>
            )}
            <div>
                <h2>
                    <a href={post.url}>{post.title}</a>
                </h2>
                {post.date && (
                    <p className="entry-date">
                        <time dateTime={post.datetime ?? undefined}>{post.date}</time>
                    </p>
                )}
                <p className="entry-excerpt" dangerouslySetInnerHTML={{ __html: excerpt(post, 30) }} />
            </div>
        </article>
    );
}
