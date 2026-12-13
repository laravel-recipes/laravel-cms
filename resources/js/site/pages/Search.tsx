import SearchForm from '../components/SearchForm';
import SiteLayout from '../layouts/SiteLayout';
import type { SearchLayoutProps } from '../types';
import { Summary } from './Archive';

/** A page of search results, rendered for each search. */
export default function Search({ head, site, query, posts, total, previous, next }: SearchLayoutProps) {
    return (
        <SiteLayout head={head} site={site}>
            <header className="archive-header">
                <h1>
                    Search results for: <span>“{query}”</span>
                </h1>
                <p className="archive-description">{total === 1 ? '1 result' : `${total} results`}</p>
                <SearchForm query={query} />
            </header>
            {posts.length === 0 && <p>Nothing matched your search. Try different words.</p>}
            {posts.map((post) => (
                <Summary post={post} key={post.id} />
            ))}
            {(previous || next) && (
                <nav className="pagination" aria-label="Search results">
                    {previous && (
                        <a className="newer" href={previous}>
                            Previous page
                        </a>
                    )}
                    {next && (
                        <a className="older" href={next}>
                            Next page
                        </a>
                    )}
                </nav>
            )}
        </SiteLayout>
    );
}
