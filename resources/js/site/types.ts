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
    entry: { id: number; kind: string; title: string };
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
}

export interface NotFoundProps {
    head: Head;
    site: Site;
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
