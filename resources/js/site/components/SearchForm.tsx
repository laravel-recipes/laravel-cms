/** A search form for the site's layouts, sending `?s=` as WordPress's does. */
export default function SearchForm({ query = '' }: { query?: string }) {
    return (
        <form role="search" method="get" action="/" className="search-form">
            <label htmlFor="search-form-input" className="screen-reader-text">
                Search
            </label>
            <input id="search-form-input" type="search" name="s" defaultValue={query} placeholder="Search…" required />
            <button type="submit">Search</button>
        </form>
    );
}
