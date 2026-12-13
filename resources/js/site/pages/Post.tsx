import { commentForm, replyLink } from '../blocks/comments';
import SiteLayout from '../layouts/SiteLayout';
import type { Comment, EntryLayoutProps } from '../types';

/**
 * A post: its title, date, author and categories, its content, its tags, links
 * to the posts before and after it, its comments, and a form to add one when it
 * takes them. Custom types use it too, unless they're given a layout of their
 * own in `render.tsx`.
 */
export default function Post({
    head,
    site,
    entry,
    date,
    featured,
    comments,
    respond,
    content,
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
    // Content with its own Comments block shows the comments and form there, so the layout doesn't repeat them.
    const ownComments = !/<!-- wp:(?:core\/)?(?:comments|post-comments-form)[\s/]/.test(content);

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
                        <img
                            src={featured.url}
                            srcSet={featured.srcset ?? undefined}
                            // As wide as the content column, or the screen when that's narrower.
                            sizes={featured.srcset ? '(max-width: 720px) 100vw, 720px' : undefined}
                            alt={featured.alt}
                            width={featured.width ?? undefined}
                            height={featured.height ?? undefined}
                            decoding="async"
                            fetchPriority={featured.priority ? 'high' : undefined}
                        />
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
            {ownComments && comments.length > 0 && (
                <section className="comments" id="comments">
                    <h2>Comments</h2>
                    <CommentList
                        comments={comments}
                        parent={null}
                        reply={respond ? { entry: entry.id, maxDepth: data.comment_depth } : null}
                    />
                </section>
            )}
            {ownComments && respond && (
                <div className="comment-form" dangerouslySetInnerHTML={{ __html: commentForm(respond) }} />
            )}
        </SiteLayout>
    );
}

/**
 * Comments with `parent`, each with its replies nested below it, and a link to
 * reply to it when the entry takes comments (`reply`).
 */
function CommentList({
    comments,
    parent,
    reply,
}: {
    comments: Comment[];
    parent: number | null;
    reply: { entry: number; maxDepth: number } | null;
}) {
    const ids = new Set(comments.map((c) => c.id));
    const here = comments.filter((c) => (c.parent !== null && ids.has(c.parent) ? c.parent : null) === parent);
    if (here.length === 0) {
        return null;
    }
    return (
        <ol className={parent === null ? 'comment-list' : 'children'}>
            {here.map((comment) => (
                <li
                    className={`comment${comment.by_post_author ? ' bypostauthor' : ''}`}
                    id={`comment-${comment.id}`}
                    key={comment.id}
                >
                    <p className="comment-meta">
                        <strong>
                            {comment.author_url ? (
                                <a href={comment.author_url} rel="external nofollow ugc">
                                    {comment.author_name}
                                </a>
                            ) : (
                                comment.author_name
                            )}
                        </strong>{' '}
                        <a href={`#comment-${comment.id}`}>
                            <time dateTime={comment.datetime ?? undefined}>{comment.date}</time>
                        </a>
                    </p>
                    <div className="comment-content" dangerouslySetInnerHTML={{ __html: comment.html }} />
                    {reply && (
                        <p
                            className="reply"
                            dangerouslySetInnerHTML={{
                                __html: replyLink(comment, comments, reply.entry, reply.maxDepth),
                            }}
                        />
                    )}
                    <CommentList comments={comments} parent={comment.id} reply={reply} />
                </li>
            ))}
        </ol>
    );
}
