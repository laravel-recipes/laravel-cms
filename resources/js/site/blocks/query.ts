/**
 * Query Loop and the blocks inside it, in the markup WordPress 7.2 gives them.
 *
 * A Query Loop picks posts from the site's content (`BlockData`) the way
 * WordPress's `build_query_vars_from_query_block` asks `WP_Query` for them. Its
 * Post Template renders its inner blocks once per post, with that post as the
 * entry they show. Each other page of a paginated loop, such as
 * `?query-1-page=2`, is rendered at publish time and stored like any page, so
 * pagination is plain links and the edge can cache every page.
 *
 * Left out on purpose: the interactivity attributes of enhanced pagination,
 * sticky posts (the CMS doesn't import them yet), and links to author archives.
 */

import type { BlockData, CurrentEntry, Listed, TermLink } from '../types';
import { esc, flag, number, string, textAlign, wrapper } from './dynamic';
import type { Attributes } from './parse';
import type { BlockContext, QueryPage } from './render';
import { register } from './render';

/** The entry a block shows as lists show it, found by its ID. */
export function listed(data: BlockData, id: number | undefined): Listed | null {
    if (id === undefined) {
        return null;
    }
    return data.posts.find((p) => p.id === id) ?? data.pages.find((p) => p.id === id) ?? null;
}

function current(context: BlockContext): Listed | null {
    return listed(context.data, context.entry?.id);
}

/**
 * An entry's excerpt as `wp_trim_words` makes it: its own excerpt, else its
 * content, without tags and cut to `length` words with an ellipsis.
 */
export function excerpt(entry: Listed, length = 55): string {
    const source = entry.excerpt ? entry.excerpt.replace(/<[^>]*>/g, ' ') : entry.words;
    const words = source.split(/\s+/).filter(Boolean);
    return words.slice(0, length).join(' ') + (words.length > length ? '&hellip;' : '');
}

function toEntry(post: Listed): CurrentEntry {
    return { id: post.id, kind: post.type, title: post.title, url: post.url, date: post.date, datetime: post.datetime };
}

const ids = (value: unknown): number[] =>
    (Array.isArray(value)
        ? value
        : typeof value === 'string'
          ? value.split(',')
          : typeof value === 'number'
            ? [value]
            : []
    )
        .map(Number)
        .filter((id) => Number.isInteger(id) && id > 0);

/** The posts a Query Loop's settings pick, in its order, before paging. */
function pick(query: Attributes, data: BlockData): Listed[] {
    const type = string(query.postType, 'post');
    let posts = type === 'post' ? data.posts : type === 'page' ? data.pages : [];

    const exclude = ids(query.exclude);
    const authors = ids(query.author);
    const parents = ids(query.parents);
    const search = string(query.search).trim().toLowerCase();
    // Newer blocks split terms into include and exclude; older ones only include.
    const tax = (query.taxQuery ?? {}) as Record<string, unknown>;
    const include = (tax.include ?? (tax.exclude ? {} : tax)) as Record<string, unknown>;
    const excluded = (tax.exclude ?? {}) as Record<string, unknown>;
    const termsOf = (post: Listed, taxonomy: string) =>
        taxonomy === 'category' ? post.categories : taxonomy === 'post_tag' ? post.tags : [];

    posts = posts.filter(
        (post) =>
            !exclude.includes(post.id) &&
            (authors.length === 0 || (post.author !== null && authors.includes(post.author))) &&
            (parents.length === 0 || (post.parent !== null && parents.includes(post.parent))) &&
            (!search || `${post.title} ${post.excerpt} ${post.words}`.toLowerCase().includes(search)) &&
            // Query Loops match a term itself, not its children.
            Object.entries(include).every(([taxonomy, terms]) => {
                const wanted = ids(terms);
                return wanted.length === 0 || termsOf(post, taxonomy).some((id) => wanted.includes(id));
            }) &&
            Object.entries(excluded).every(([taxonomy, terms]) => {
                const unwanted = ids(terms);
                return !termsOf(post, taxonomy).some((id) => unwanted.includes(id));
            }),
    );
    if (query.sticky === 'only') {
        posts = [];
    }

    const ascending = query.order === 'asc';
    const orderBy = string(query.orderBy, 'date');
    const compare = (a: Listed, b: Listed): number => {
        if (orderBy === 'title') {
            return a.title.localeCompare(b.title, undefined, { sensitivity: 'base' });
        }
        if (orderBy === 'menu_order') {
            return a.menu_order - b.menu_order;
        }
        return (a.timestamp ?? 0) - (b.timestamp ?? 0);
    };
    return [...posts].sort((a, b) => (ascending ? compare(a, b) : compare(b, a)));
}

register('core/query', ({ attrs, context, renderInner }) => {
    const query = (attrs.query ?? {}) as Attributes;
    const key = typeof attrs.queryId === 'number' ? `query-${attrs.queryId}-page` : 'query-page';

    // An inherited query shows the page's own posts. On an entry that's the entry itself.
    if (flag(query.inherit)) {
        const entry = current(context);
        return renderInner({ query: { posts: entry ? [entry] : [], key, page: 1, pages: 1 } });
    }

    const perPage = Math.max(1, number(query.perPage, context.data.posts_per_page));
    const offset = Math.max(0, number(query.offset, 0));
    const picked = pick(query, context.data).slice(offset);
    let pages = Math.ceil(picked.length / perPage);
    const limit = number(query.pages, 0);
    if (limit > 0) {
        pages = Math.min(pages, limit);
    }
    const page = context.pageOf[key] ?? 1;
    const posts = page <= pages ? picked.slice((page - 1) * perPage, page * perPage) : [];
    if (pages > 1) {
        context.paginated.set(key, pages);
    }
    const loop: QueryPage = { posts, key, page, pages };
    return renderInner({ query: loop });
});

/** The classes WordPress's `post_class` gives a post. */
function postClasses(post: Listed, data: BlockData): string {
    const slugs = (terms: TermLink[], of: number[], prefix: string) =>
        terms
            .filter((term) => of.includes(term.id))
            .sort((a, b) => a.name.localeCompare(b.name))
            .map((term) => `${prefix}-${term.slug}`);
    return [
        'wp-block-post',
        `post-${post.id}`,
        post.type,
        `type-${post.type}`,
        'status-publish',
        post.type === 'post' && 'format-standard',
        post.featured && 'has-post-thumbnail',
        'hentry',
        ...slugs(data.categories, post.categories, 'category'),
        ...slugs(data.tags, post.tags, 'tag'),
    ]
        .filter(Boolean)
        .join(' ');
}

register('core/post-template', ({ attrs, context, renderInner }) => {
    const posts = context.query?.posts ?? [];
    if (posts.length === 0) {
        return '';
    }
    const items = posts
        .map(
            (post) =>
                `<li class="${esc(postClasses(post, context.data))}">${renderInner({ entry: toEntry(post) })}</li>`,
        )
        .join('');
    const layout = (attrs.layout ?? {}) as { type?: string; columnCount?: number };
    const columns = layout.type === 'grid' && layout.columnCount ? `columns-${layout.columnCount}` : false;
    return `<ul ${wrapper(attrs, 'post-template', [columns])}>${items}</ul>`;
});

register('core/query-no-results', ({ attrs, context, html }) => {
    if (!context.query || context.query.posts.length > 0) {
        return '';
    }
    return `<div ${wrapper(attrs, 'query-no-results')}>${html}</div>`;
});

register('core/post-excerpt', ({ attrs, context }) => {
    const post = current(context);
    if (!post) {
        return '';
    }
    const text = excerpt(post, number(attrs.excerptLength, 55));
    if (!text) {
        return '';
    }
    const moreText = string(attrs.moreText);
    const more = moreText ? `<a class="wp-block-post-excerpt__more-link" href="${esc(post.url)}">${moreText}</a>` : '';
    const newLine = flag(attrs.showMoreOnNewLine, true);
    let content = `<p class="wp-block-post-excerpt__excerpt">${text}${more && !newLine ? ` ${more}` : ''}</p>`;
    if (more && newLine) {
        content += `<p class="wp-block-post-excerpt__more-text">${more}</p>`;
    }
    return `<div ${wrapper(attrs, 'post-excerpt', [textAlign(attrs)])}>${content}</div>`;
});

register('core/post-terms', ({ attrs, context }) => {
    const post = current(context);
    const taxonomy = string(attrs.term);
    const terms = taxonomy === 'category' ? context.data.categories : taxonomy === 'post_tag' ? context.data.tags : [];
    const of = taxonomy === 'category' ? post?.categories : post?.tags;
    const shown = terms.filter((term) => of?.includes(term.id)).sort((a, b) => a.name.localeCompare(b.name));
    if (shown.length === 0) {
        return '';
    }
    const separator = `<span class="wp-block-post-terms__separator">${esc(string(attrs.separator, ', '))}</span>`;
    let links = shown.map((term) => `<a href="${esc(term.url)}" rel="tag">${esc(term.name)}</a>`).join(separator);
    if (string(attrs.prefix)) {
        links = `<span class="wp-block-post-terms__prefix">${string(attrs.prefix)}</span>${links}`;
    }
    if (string(attrs.suffix)) {
        links += `<span class="wp-block-post-terms__suffix">${string(attrs.suffix)}</span>`;
    }
    return `<div ${wrapper(attrs, 'post-terms', [`taxonomy-${taxonomy}`, textAlign(attrs)])}>${links}</div>`;
});

register('core/post-featured-image', ({ attrs, context }) => {
    const post = current(context);
    const image = post?.featured;
    if (!post || !image) {
        return '';
    }
    const isLink = flag(attrs.isLink);
    let style = '';
    if (string(attrs.height)) {
        style += `height:${string(attrs.height)};`;
    }
    if (string(attrs.aspectRatio)) {
        style += `aspect-ratio:${string(attrs.aspectRatio)};`;
    }
    const scale = string(attrs.scale, 'cover');
    if (scale) {
        style += `object-fit:${scale};`;
    }
    const size = (name: string, value: number | null) => (value ? ` ${name}="${value}"` : '');
    // A linked image is the link's text, so its alt text is the post's title.
    const alt = isLink ? post.title : image.alt;
    const srcset = image.srcset ? ` srcset="${esc(image.srcset)}" sizes="${esc(image.sizes ?? '')}"` : '';
    let html = `<img${size('width', image.width)}${size('height', image.height)} src="${esc(image.url)}" class="attachment-post-thumbnail size-post-thumbnail wp-post-image" alt="${esc(alt)}"${style ? ` style="${esc(style)}"` : ''}${srcset} />`;
    if (isLink) {
        const rel = attrs.rel ? `rel="${esc(string(attrs.rel))}"` : '';
        html = `<a href="${esc(post.url)}" target="${esc(string(attrs.linkTarget, '_self'))}" ${rel}>${html}</a>`;
    }
    const width = string(attrs.width) ? ` style="width:${esc(string(attrs.width))};"` : '';
    return `<figure ${wrapper(attrs, 'post-featured-image')}${width}>${html}</figure>`;
});

register('core/post-author-name', ({ attrs, context }) => {
    const post = current(context);
    const name = post?.author != null ? context.data.authors[String(post.author)] : undefined;
    if (!name) {
        return '';
    }
    // The CMS has no author archives yet, so the name isn't linked to one.
    return `<div ${wrapper(attrs, 'post-author-name', [textAlign(attrs)])}>${esc(name)}</div>`;
});

register('core/read-more', ({ attrs, context }) => {
    const entry = context.entry;
    if (!entry) {
        return '';
    }
    const text = string(attrs.content) || 'Read more';
    const target = esc(string(attrs.linkTarget, '_self'));
    return `<a ${wrapper(attrs, 'read-more')} href="${esc(entry.url)}" target="${target}">${text}<span class="screen-reader-text">: ${esc(entry.title)}</span></a>`;
});

/** The URL of a Query Loop's page: the page itself for the first, else with its parameter. */
function pageUrl(context: BlockContext, page: number): string {
    const base = context.entry?.url ?? '/';
    const query = context.query;
    if (page === 1 || !query) {
        return base;
    }
    return `${base}${base.includes('?') ? '&' : '?'}${query.key}=${page}`;
}

register('core/query-pagination', ({ attrs, context, renderInner }) => {
    if (!context.query) {
        return '';
    }
    const content = renderInner({
        pagination: { arrow: string(attrs.paginationArrow, 'none'), showLabel: flag(attrs.showLabel, true) },
    });
    if (!content.trim()) {
        return '';
    }
    return `<nav ${wrapper(attrs, 'query-pagination')} aria-label="Pagination">${content}</nav>`;
});

const ARROWS: Record<string, [string, string]> = { arrow: ['←', '→'], chevron: ['«', '»'] };

function pageLink(attrs: Attributes, context: BlockContext, direction: 'previous' | 'next'): string {
    const query = context.query;
    if (!query) {
        return '';
    }
    const page = direction === 'next' ? query.page + 1 : query.page - 1;
    if (page < 1 || page > query.pages) {
        return '';
    }
    const arrowName = context.pagination?.arrow ?? 'none';
    const arrows = ARROWS[arrowName];
    const arrow = arrows
        ? `<span class='wp-block-query-pagination-${direction}-arrow is-arrow-${arrowName}' aria-hidden='true'>${arrows[direction === 'next' ? 1 : 0]}</span>`
        : '';
    const text = string(attrs.label) || (direction === 'next' ? 'Next Page' : 'Previous Page');
    // Without a label, an arrow stands for it, so the link names its page for screen readers.
    const showLabel = context.pagination?.showLabel !== false || !arrow;
    const label = showLabel ? text : '';
    const aria = showLabel ? '' : ` aria-label="${esc(text)}"`;
    const inner = direction === 'next' ? `${label}${arrow}` : `${arrow}${label}`;
    return `<a href="${esc(pageUrl(context, page))}" ${wrapper(attrs, `query-pagination-${direction}`)}${aria}>${inner}</a>`;
}

register('core/query-pagination-previous', ({ attrs, context }) => pageLink(attrs, context, 'previous'));
register('core/query-pagination-next', ({ attrs, context }) => pageLink(attrs, context, 'next'));

register('core/query-pagination-numbers', ({ attrs, context }) => {
    const query = context.query;
    if (!query || query.pages < 2) {
        return '';
    }
    // WordPress's paginate_links, with one page at each end and `midSize` around the current one.
    const mid = number(attrs.midSize, 2);
    const items: string[] = [];
    let dots = false;
    for (let n = 1; n <= query.pages; n++) {
        if (n === query.page) {
            items.push(`<span aria-current="page" class="page-numbers current">${n}</span>`);
            dots = true;
        } else if (n <= 1 || (n >= query.page - mid && n <= query.page + mid) || n > query.pages - 1) {
            items.push(`<a class="page-numbers" href="${esc(pageUrl(context, n))}">${n}</a>`);
            dots = true;
        } else if (dots) {
            items.push('<span class="page-numbers dots">&hellip;</span>');
            dots = false;
        }
    }
    return `<div ${wrapper(attrs, 'query-pagination-numbers')}>${items.join('\n')}</div>`;
});
