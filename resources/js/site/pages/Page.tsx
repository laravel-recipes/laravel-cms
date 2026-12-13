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
                        <img src={featured.url} alt={featured.alt} />
                    </figure>
                )}
                <div className="entry-content" dangerouslySetInnerHTML={{ __html: html }} />
            </article>
        </SiteLayout>
    );
}
