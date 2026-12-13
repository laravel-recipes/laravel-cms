import SiteLayout from '../layouts/SiteLayout';
import type { EntryLayoutProps } from '../types';

/** A page: its title, featured image and content, with no date or author. */
export default function Page({ head, site, entry, featured, html, css }: EntryLayoutProps) {
    return (
        <SiteLayout head={head} site={site} css={css}>
            <article className={`entry entry-${entry.kind}`}>
                <h1 className="entry-title">{entry.title}</h1>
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
            </article>
        </SiteLayout>
    );
}
