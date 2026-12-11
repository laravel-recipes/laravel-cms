import SiteLayout from '../layouts/SiteLayout';
import type { EntryProps } from '../types';

/** An entry's page. `html` is its content, already rendered from blocks, and `css` the styles its blocks need. */
export default function Entry({
    head,
    site,
    entry,
    date,
    featured,
    comments,
    html,
    css,
}: EntryProps & { html: string; css: string }) {
    return (
        <SiteLayout head={head} site={site} css={css}>
            <article className={`entry entry-${entry.kind}`}>
                <h1 className="entry-title">{entry.title}</h1>
                {date && (
                    <p className="entry-date">
                        <time>{date}</time>
                    </p>
                )}
                {featured && (
                    <figure className="featured-image">
                        <img src={featured.url} alt={featured.alt} />
                    </figure>
                )}
                <div className="entry-content" dangerouslySetInnerHTML={{ __html: html }} />
            </article>
            {comments.length > 0 && (
                <section className="comments">
                    <h2>Comments</h2>
                    {comments.map((comment, index) => (
                        <div key={index}>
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
