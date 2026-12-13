import type { PaletteColor } from './palette';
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
    palette: PaletteColor[];
}

export interface Head {
    title: string;
    description: string | null;
    canonical: string | null;
    noindex: boolean;
}

/** An approved comment on the page's entry, threaded by `parent`. */
export interface Comment {
    id: number;
    parent: number | null;
    author_name: string;
    author_url: string;
    /** The commenter's login, when they're a user of the site. */
    author_login: string | null;
    by_post_author: boolean;
    date: string;
    datetime: string | null;
    /** Sanitized by the CMS, as WordPress filters commenters' HTML, in paragraphs. */
    html: string;
}

/** Where an entry's comment form posts, when the entry takes comments. */
export interface Respond {
    action: string;
    entry: number;
    /** The entry's URL, which the form's Cancel reply link returns to. */
    url: string;
    /** Whether commenters must give their name and email. */
    required: boolean;
}

export interface EntryProps {
    head: Head;
    site: Site;
    entry: CurrentEntry;
    date: string | null;
    featured: ShownImage | null;
    /** The entry's content in WordPress's block format, with shortcodes already rendered. */
    content: string;
    comments: Comment[];
    respond: Respond | null;
}

/** What every entry layout gets: the entry's props, its rendered content and the site's content. */
export interface EntryLayoutProps extends EntryProps {
    /** The entry's content, rendered from its blocks. */
    html: string;
    /** The styles its blocks' layouts need. */
    css: string;
    /** The entry as lists show it, with its terms, author and featured image. Private entries have none. */
    listed: Listed | null;
    data: BlockData;
}

/** A list of posts: the front page or posts page, or a category, tag or date archive. */
export interface ArchiveProps {
    head: Head;
    site: Site;
    /** The IDs of the posts on this page, which `BlockData` has. */
    posts: number[];
    /** What an archive lists, such as `Category: News`. The front and posts pages have none. */
    archive: { label: string; name: string; description: string | null } | null;
    /** The URLs of the pages of newer and older posts. */
    newer: string | null;
    older: string | null;
}

/** A page of search results. */
export interface SearchProps {
    head: Head;
    site: Site;
    query: string;
    /** The IDs of the results on this page, which `BlockData` has. */
    posts: number[];
    total: number;
    previous: string | null;
    next: string | null;
}

export interface SearchLayoutProps extends Omit<SearchProps, 'posts'> {
    posts: Listed[];
}

export interface ArchiveLayoutProps extends Omit<ArchiveProps, 'posts'> {
    posts: Listed[];
    data: BlockData;
}

/** A short page that tells a visitor what happened, such as after posting a comment. */
export interface MessageProps {
    head: Head;
    site: Site;
    title: string;
    /** The message, as HTML. */
    html: string;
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
    /** The WordPress page template it was given, such as `page-no-title`, which can pick its layout. */
    template?: string | null;
    /** Its approved comments, which the page's own entry has and a Query Loop's posts don't. */
    comments?: Comment[];
    /** Where its comment form posts, which the page's own entry has when it takes comments. */
    respond?: Respond | null;
}

/** A published post or page as lists and Query Loops show it. */
export interface Listed {
    id: number;
    type: 'post' | 'page';
    parent: number | null;
    menu_order: number;
    title: string;
    url: string;
    date: string | null;
    datetime: string | null;
    /** Seconds since 1970, for sorting by date. */
    timestamp: number | null;
    /** Its own excerpt, as WordPress stores it. */
    excerpt: string;
    /** The start of its content as escaped text, at most 101 words, for an excerpt when it has none. */
    words: string;
    author: number | null;
    categories: number[];
    tags: number[];
    featured: ShownImage | null;
    /** Its approved comments. */
    comment_count: number;
}

/** The site's content that dynamic blocks show, sent once for every page. */
export interface BlockData {
    name: string;
    tagline: string;
    front_page_id: number | null;
    /** Every published post, newest first. */
    posts: Listed[];
    /** Published pages, by menu order then title. */
    pages: Listed[];
    /** Authors' display names, by user ID. */
    authors: Record<string, string>;
    /** How many posts a list shows per page. */
    posts_per_page: number;
    /** How deep comments nest: 1 when threading is off. */
    comment_depth: number;
    comments_newest_first: boolean;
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
    slug: string;
    url: string;
    parent: number | null;
    /** Its published posts. */
    count: number;
}

export type PageRequest =
    | { path: string; page: 'entry'; props: EntryProps }
    | { path: string; page: 'archive'; props: ArchiveProps }
    | { path: string; page: 'search'; props: SearchProps }
    | { path: string; page: 'not_found'; props: NotFoundProps }
    | { path: string; page: 'message'; props: MessageProps };

export interface PageResult {
    path: string;
    html: string;
    unrendered: string[];
    /** The page's other Query Loop pages, by query string such as `query-1-page=2`. */
    variants: { query: string; html: string }[];
}

/**
 * A library image at full size, with WordPress's `srcset` of its smaller copies
 * and the `sizes` WordPress would give it. Layouts that know how wide they show
 * an image pass their own `sizes`, so browsers load a copy that fits.
 */
export interface ShownImage {
    url: string;
    alt: string;
    width: number | null;
    height: number | null;
    srcset: string | null;
    sizes: string | null;
    /** Whether to fetch it before anything else, as the first big image at the top of an entry. */
    priority: boolean;
}
