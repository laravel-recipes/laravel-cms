import SiteLayout from '../layouts/SiteLayout';
import type { EntryLayoutProps } from '../types';

/**
 * A post: its title, date, author and categories, its content, its tags, links
 * to the posts before and after it, and its comments. Custom types use it too,
 * unless they're given a layout of their own in `render.tsx`.
 */
export default function Post({
    head,
    site,
    entry,
    date,
    featured,
    comments,
    html,
    css,
    listed,
    data,
}: EntryLayoutProps) {
    const author = listed?.author != null ? data.authors[String(listed.author)] : undefined;
    const categories = data.categories.filter((term) => listed?.categories.includes(term.id));
    const tags = data.tags.filter((term) => listed?.tags.includes(term.id));
    // Posts arrive newest first.
    const index = data.posts.findIndex((post) => post.id === entry.id);
    const newer = index > 0 ? data.posts[index - 1] : null;
    const older = index >= 0 ? (data.posts[index + 1] ?? null) : null;

    return (
        <SiteLayout head={head} site={site} css={css}>
            <article className={`entry entry-${entry.kind}`}>
                <header className="entry-header">
                    <h1 className="entry-title">{entry.title}</h1>
                    <p className="entry-meta">
                        {date && <time dateTime={entry.datetime ?? undefined}>{date}</time>}
                        {author && <span className="entry-author">{author}</span>}
                        {categories.length > 0 && (
                            <span className="entry-categories">
                                {categories.map((term, i) => (
                                    <span key={term.id}>
                                        {i > 0 && ', '}
                                        <a href={term.url}>{term.name}</a>
                                    </span>
                                ))}
                            </span>
                        )}
                    </p>
                </header>
                {featured && (
                    <figure className="featured-image">
                        <img src={featured.url} alt={featured.alt} />
                    </figure>
                )}
                <div className="entry-content" dangerouslySetInnerHTML={{ __html: html }} />
                {tags.length > 0 && (
                    <ul className="entry-tags" aria-label="Tags">
                        {tags.map((term) => (
                            <li key={term.id}>
                                <a href={term.url} rel="tag">
                                    {term.name}
                                </a>
                            </li>
                        ))}
                    </ul>
                )}
            </article>
            {(newer || older) && (
                <nav className="post-navigation" aria-label="Posts">
                    {older && (
                        <a className="previous" href={older.url}>
                            <span>Previous</span>
                            {older.title}
                        </a>
                    )}
                    {newer && (
                        <a className="next" href={newer.url}>
                            <span>Next</span>
                            {newer.title}
                        </a>
                    )}
                </nav>
            )}
            {comments.length > 0 && (
                <section className="comments">
                    <h2>Comments</h2>
                    {comments.map((comment, index) => (
                        <div className="comment" key={index}>
                            <p className="comment-meta">
                                <strong>{comment.author_name}</strong> <time>{comment.date}</time>
                            </p>
                            <div dangerouslySetInnerHTML={{ __html: comment.html }} />
                        </div>
                    ))}
                </section>
            )}
        </SiteLayout>
    );
}
