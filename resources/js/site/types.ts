/** What the CMS sends the renderer for each public page. */

export interface MenuItem {
    title: string;
    url: string;
    children: MenuItem[];
}

export interface Site {
    name: string;
    tagline: string;
    menu: MenuItem[];
}

export interface Head {
    title: string;
    description: string | null;
    canonical: string | null;
    noindex: boolean;
}

export interface Comment {
    author_name: string;
    date: string;
    /** Sanitized by the CMS, as WordPress filters commenters' HTML. */
    html: string;
}

export interface EntryProps {
    head: Head;
    site: Site;
    entry: CurrentEntry;
    date: string | null;
    featured: { url: string; alt: string } | null;
    /** The entry's content in WordPress's block format, with shortcodes already rendered. */
    content: string;
    comments: Comment[];
}

export interface PostsProps {
    head: Head;
    site: Site;
    posts: { title: string; url: string; date: string | null }[];
    /** What an archive lists, such as `Category: News`. The front and posts pages have none. */
    archive: { label: string; name: string; description: string | null } | null;
    /** The URLs of the pages of newer and older posts. */
    newer: string | null;
    older: string | null;
}

export interface NotFoundProps {
    head: Head;
    site: Site;
}

/** The entry a page shows, which blocks such as Post Title read. */
export interface CurrentEntry {
    id: number;
    kind: string;
    title: string;
    url: string;
    date: string | null;
    /** The date in ISO 8601, for `<time datetime>`. */
    datetime: string | null;
}

/** The site's content that dynamic blocks show, sent once for every page. */
export interface BlockData {
    name: string;
    tagline: string;
    front_page_id: number | null;
    /** The most recent posts, newest first. */
    posts: {
        id: number;
        title: string;
        url: string;
        date: string | null;
        datetime: string | null;
        /** The post's own excerpt, as HTML. */
        excerpt: string;
        /** The start of its content as escaped text, for an excerpt when it has none. */
        words: string;
        categories: number[];
    }[];
    /** Published pages, by menu order then title. */
    pages: { id: number; parent: number | null; title: string; url: string }[];
    categories: TermLink[];
    tags: TermLink[];
    /** Months with posts, newest first. */
    archives: { label: string; url: string; count: number }[];
    /** The most recent approved comments, newest first. */
    comments: {
        id: number;
        author: string;
        author_url: string;
        entry_title: string;
        url: string;
        date: string | null;
        datetime: string | null;
        /** The comment's first 20 words, as escaped text. */
        excerpt: string;
    }[];
    /** Navigation menus made in the block editor, by ID: their title and blocks. */
    navigations: Record<string, { title: string; content: string }>;
    /** The classic menu, which a navigation block with no menu of its own shows. */
    menu: MenuItem[];
}

/** A category or tag, by name. */
export interface TermLink {
    id: number;
    name: string;
    url: string;
    parent: number | null;
    /** Its published posts. */
    count: number;
}

export type PageRequest =
    | { path: string; page: 'entry'; props: EntryProps }
    | { path: string; page: 'posts'; props: PostsProps }
    | { path: string; page: 'not_found'; props: NotFoundProps };

export interface PageResult {
    path: string;
    html: string;
    unrendered: string[];
}
