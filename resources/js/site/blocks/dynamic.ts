/**
 * Components for core's dynamic blocks: blocks that save no HTML, which WordPress
 * renders from the site's content each time. These render from the content the
 * CMS sends with each page (`BlockData`), into the markup WordPress 7.2 gives.
 *
 * Pages are static HTML, so nothing here relies on WordPress's interactivity
 * scripts: navigation always renders as a plain list, the way it does with its
 * overlay menu turned off, and submenus open on hover and focus with CSS.
 */

import type { BlockData, TermLink } from '../types';
import type { Attributes } from './parse';
import type { BlockContext } from './render';
import { register } from './render';

/** Escapes text and attribute values, leaving entities already in them alone, as WordPress's esc_attr does. */
export function esc(value: string): string {
    return value
        .replace(/&(?!(?:#\d+|#x[0-9a-f]+|[a-z][a-z0-9]*);)/gi, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#039;');
}

/**
 * The class attribute WordPress's get_block_wrapper_attributes writes: the
 * block's own classes, then its alignment and custom class, then `wp-block-…`.
 */
export function wrapper(attrs: Attributes, name: string, own: (string | false | undefined)[] = []): string {
    const classes = [
        ...own,
        typeof attrs.align === 'string' && `align${attrs.align}`,
        typeof attrs.className === 'string' && attrs.className.trim(),
        `wp-block-${name}`,
    ].filter(Boolean);
    return `class="${esc(classes.join(' '))}"`;
}

export const string = (value: unknown, fallback = ''): string => (typeof value === 'string' ? value : fallback);
export const number = (value: unknown, fallback: number): number => (typeof value === 'number' ? value : fallback);
export const flag = (value: unknown, fallback = false): boolean => (typeof value === 'boolean' ? value : fallback);

export function heading(attrs: Attributes, fallback: number): string {
    const level = number(attrs.level, fallback);
    return level === 0 ? 'p' : `h${Math.trunc(level)}`;
}

export function textAlign(attrs: Attributes): string | false {
    return typeof attrs.textAlign === 'string' && attrs.textAlign !== '' && `has-text-align-${attrs.textAlign}`;
}

register('core/site-title', ({ attrs, context }) => {
    const name = context.data.name;
    if (!name.trim()) {
        return '';
    }
    const tag = heading(attrs, 1);
    let title = esc(name);
    if (flag(attrs.isLink, true)) {
        const current = context.entry !== null && context.entry.id === context.data.front_page_id;
        const target = esc(string(attrs.linkTarget) || '_self');
        title = `<a href="/" target="${target}" rel="home"${current ? ' aria-current="page"' : ''}>${title}</a>`;
    }
    return `<${tag} ${wrapper(attrs, 'site-title', [textAlign(attrs)])}>${title}</${tag}>`;
});

register('core/site-tagline', ({ attrs, context }) => {
    if (!context.data.tagline) {
        return '';
    }
    const level = number(attrs.level, 0);
    const tag = level === 0 ? 'p' : `h${level}`;
    return `<${tag} ${wrapper(attrs, 'site-tagline', [textAlign(attrs)])}>${esc(context.data.tagline)}</${tag}>`;
});

register('core/post-title', ({ attrs, context }) => {
    const entry = context.entry;
    if (!entry?.title) {
        return '';
    }
    const tag = heading(attrs, 2);
    let title = esc(entry.title);
    if (flag(attrs.isLink)) {
        const rel = attrs.rel ? `rel="${esc(string(attrs.rel))}"` : '';
        title = `<a href="${esc(entry.url)}" target="${esc(string(attrs.linkTarget, '_self'))}" ${rel}>${title}</a>`;
    }
    return `<${tag} ${wrapper(attrs, 'post-title', [textAlign(attrs)])}>${title}</${tag}>`;
});

register('core/post-date', ({ attrs, context }) => {
    const entry = context.entry;
    if (!entry?.datetime) {
        return '';
    }
    const format = string(attrs.format);
    const date = format ? phpDate(format, entry.datetime) : (entry.date ?? '');
    let time = `<time datetime="${esc(entry.datetime)}">${esc(date)}</time>`;
    if (flag(attrs.isLink)) {
        time = `<a href="${esc(entry.url)}">${time}</a>`;
    }
    return `<div ${wrapper(attrs, 'post-date', [textAlign(attrs)])}>${time}</div>`;
});

register('core/latest-posts', ({ attrs, context }) => {
    const categories = Array.isArray(attrs.categories)
        ? (attrs.categories as { id?: unknown }[]).map((c) => Number(c.id))
        : [];
    let posts = context.data.posts.filter(
        (post) => categories.length === 0 || post.categories.some((id) => categories.includes(id)),
    );
    // Posts arrive newest first, and titles sort A to Z.
    const byTitle = attrs.orderBy === 'title';
    if (byTitle) {
        posts = [...posts].sort((a, b) => a.title.localeCompare(b.title));
    }
    if (byTitle !== (attrs.order === 'asc')) {
        posts = [...posts].reverse();
    }
    posts = posts.slice(0, number(attrs.postsToShow, 5));

    const showDate = flag(attrs.displayPostDate);
    const showExcerpt =
        flag(attrs.displayPostContent) && string(attrs.displayPostContentRadio, 'excerpt') === 'excerpt';
    const excerptLength = number(attrs.excerptLength, 55);
    const items = posts.map((post) => {
        const title = post.title ? esc(post.title) : '(no title)';
        let item = `<li><a class="wp-block-latest-posts__post-title" href="${esc(post.url)}">${title}</a>`;
        if (showDate && post.datetime) {
            item += `<time datetime="${esc(post.datetime)}" class="wp-block-latest-posts__post-date">${esc(post.date ?? '')}</time>`;
        }
        if (showExcerpt) {
            let excerpt = post.excerpt;
            if (!excerpt) {
                const words = post.words.split(' ').filter(Boolean);
                excerpt = words.slice(0, excerptLength).join(' ');
                if (words.length > excerptLength) {
                    excerpt += `… <a class="wp-block-latest-posts__read-more" href="${esc(post.url)}" rel="noopener">Read more<span class="screen-reader-text">: ${title}</span></a>`;
                }
            }
            item += `<div class="wp-block-latest-posts__post-excerpt">${excerpt}</div>`;
        }
        return `${item}</li>\n`;
    });

    const layout = (attrs.layout ?? {}) as { type?: string; columnCount?: number };
    const grid = (layout.type ?? (attrs.postLayout === 'grid' ? 'grid' : 'default')) === 'grid';
    const columns = layout.columnCount ?? attrs.columns;
    const classes = [
        'wp-block-latest-posts__list',
        grid && 'is-grid',
        grid && Boolean(columns) && `columns-${String(columns)}`,
        showDate && 'has-dates',
    ];
    return `<ul ${wrapper(attrs, 'latest-posts', classes)}>${items.join('')}</ul>`;
});

const SUBMENU_ICON =
    '<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true" focusable="false"><path d="M1.50002 4L6.00002 8L10.5 4" stroke-width="1.5"></path></svg>';

register('core/page-list', ({ attrs, context }) => {
    const { pages, front_page_id: front } = context.data;
    const entryId = context.entry?.id;
    const inNavigation = context.ancestors.includes('core/navigation');
    const nested = context.ancestors.includes('core/navigation-submenu');
    const parentOf = new Map(pages.map((page) => [page.id, page.parent]));
    const activeAncestors: number[] = [];
    for (let id = entryId === undefined ? null : (parentOf.get(entryId) ?? null); id; id = parentOf.get(id) ?? null) {
        activeAncestors.push(id);
    }
    const children = (parent: number | null) =>
        pages.filter((page) => (page.parent && parentOf.has(page.parent) ? page.parent : null) === parent);

    const list = (parent: number | null): string =>
        children(parent)
            .map((page) => {
                const kids = children(page.id).length > 0;
                const active = page.id === entryId;
                const classes = [
                    'wp-block-pages-list__item',
                    active && 'current-menu-item',
                    activeAncestors.includes(page.id) && 'current-menu-ancestor',
                    kids && 'has-child',
                    inNavigation && 'wp-block-navigation-item open-on-hover-click',
                    page.id === front && 'menu-item-home',
                ].filter(Boolean);
                const title = page.title ? esc(page.title) : '(no title)';
                const linkClass = `wp-block-pages-list__item__link${inNavigation ? ' wp-block-navigation-item__content' : ''}`;
                let item = `<li class="${classes.join(' ')}"><a class="${linkClass}" href="${esc(page.url)}"${active ? ' aria-current="page"' : ''}>${title}</a>`;
                if (kids) {
                    if (inNavigation) {
                        item += `<button aria-label="${title} submenu" class="wp-block-navigation__submenu-icon wp-block-navigation-submenu__toggle" aria-expanded="false">${SUBMENU_ICON}</button>`;
                    }
                    item += `<ul class="wp-block-navigation__submenu-container">${list(page.id)}</ul>`;
                }
                return `${item}</li>`;
            })
            .join('');

    const parent = number(attrs.parentPageID, 0);
    if (pages.length === 0 || (parent !== 0 && children(parent).length === 0)) {
        return '';
    }
    const items = list(parent === 0 ? null : parent);
    return nested ? items : `<ul ${wrapper(attrs, 'page-list')}>${items}</ul>`;
});

register('core/categories', ({ attrs, context }) => {
    const taxonomy = string(attrs.taxonomy, 'category');
    const terms = taxonomy === 'post_tag' ? context.data.tags : context.data.categories;
    const showEmpty = flag(attrs.showEmpty);
    const counts = flag(attrs.showPostCounts);
    const hierarchical = flag(attrs.showHierarchy);
    const visible = terms.filter((term) => showEmpty || term.count > 0);
    const item = (term: TermLink, inner: string) =>
        `\t<li class="cat-item cat-item-${term.id}"><a href="${esc(term.url)}">${esc(term.name)}</a>${counts ? ` (${term.count})` : ''}\n${inner}</li>\n`;
    const level = (parent: number | null, depth: number): string =>
        visible
            .filter((term) => term.parent === parent)
            .map((term) => {
                const kids = level(term.id, depth + 1);
                const indent = '\t'.repeat(depth);
                return item(term, kids ? `${indent}<ul class='children'>\n${kids}${indent}</ul>\n` : '');
            })
            .join('');
    const onlyTop = flag(attrs.showOnlyTopLevel);
    const items = hierarchical
        ? level(null, 1)
        : visible
              .filter((term) => !onlyTop || term.parent === null)
              .map((term) => item(term, ''))
              .join('');
    const empty = `\t<li class="cat-item-none">No categories</li>`;
    const classes = ['wp-block-categories-list', `wp-block-categories-taxonomy-${taxonomy}`];
    return `<ul ${wrapper(attrs, 'categories', classes)}>${items || empty}</ul>`;
});

register('core/tag-cloud', ({ attrs, context }) => {
    const taxonomy = string(attrs.taxonomy, 'post_tag');
    const all = (taxonomy === 'category' ? context.data.categories : context.data.tags).filter((t) => t.count > 0);
    const tags = [...all]
        .sort((a, b) => b.count - a.count)
        .slice(0, number(attrs.numberOfTags, 45))
        .sort((a, b) => a.name.localeCompare(b.name));
    if (tags.length === 0) {
        return '';
    }
    const smallestAttr = string(attrs.smallestFontSize, '8pt');
    const unit = /^[0-9.]+([a-z%]+)$/i.exec(smallestAttr)?.[1] ?? 'pt';
    const smallest = parseFloat(smallestAttr) || 0;
    const largest = parseFloat(string(attrs.largestFontSize, '22pt')) || 0;
    const min = Math.min(...tags.map((t) => t.count));
    const spread = Math.max(...tags.map((t) => t.count)) - min || 1;
    const step = (largest - smallest < 0 ? 1 : largest - smallest) / spread;
    const showCount = flag(attrs.showTagCounts);
    const links = tags.map((tag, index) => {
        // PHP writes floats with 14 significant digits.
        const size = String(parseFloat((smallest + (tag.count - min) * step).toPrecision(14)));
        const label = `${esc(tag.name)} (${tag.count} ${tag.count === 1 ? 'item' : 'items'})`;
        const count = showCount ? `<span class="tag-link-count"> (${tag.count})</span>` : '';
        return `<a href="${esc(tag.url)}" class="tag-cloud-link tag-link-${tag.id} tag-link-position-${index + 1}" style="font-size: ${size}${unit};" aria-label="${label}">${esc(tag.name)}${count}</a>`;
    });
    return `<p ${wrapper(attrs, 'tag-cloud')}>${links.join('\n')}</p>`;
});

register('core/archives', ({ attrs, context }) => {
    const counts = flag(attrs.showPostCounts);
    const items = context.data.archives
        .map(
            (month) =>
                `\t<li><a href='${esc(month.url)}'>${esc(month.label)}</a>${counts ? `&nbsp;(${month.count})` : ''}</li>\n`,
        )
        .join('');
    if (!items) {
        return `<div ${wrapper(attrs, 'archives')}>No archives to show.</div>`;
    }
    return `<ul ${wrapper(attrs, 'archives', ['wp-block-archives-list'])}>${items}</ul>`;
});

register('core/latest-comments', ({ attrs, context }) => {
    // Avatars come from Gravatar, which would send visitors' browsers to a third party, so they're left out.
    const showDate = flag(attrs.displayDate, true);
    const showExcerpt = flag(attrs.displayExcerpt, true);
    const comments = context.data.comments.slice(0, number(attrs.commentsToShow, 5));
    const classes = [showDate && 'has-dates', showExcerpt && 'has-excerpts'];
    if (comments.length === 0) {
        return `<div ${wrapper(attrs, 'latest-comments', ['no-comments'])}>No comments to show.</div>`;
    }
    const items = comments.map((comment) => {
        const author = comment.author_url
            ? `<a class="wp-block-latest-comments__comment-author" href="${esc(comment.author_url)}">${esc(comment.author)}</a>`
            : `<span class="wp-block-latest-comments__comment-author">${esc(comment.author)}</span>`;
        let item = `<li class="wp-block-latest-comments__comment"><article><footer class="wp-block-latest-comments__comment-meta">${author} on <a class="wp-block-latest-comments__comment-link" href="${esc(comment.url)}#comment-${comment.id}">${esc(comment.entry_title)}</a>`;
        if (showDate && comment.datetime) {
            item += `<time datetime="${esc(comment.datetime)}" class="wp-block-latest-comments__comment-date">${esc(comment.date ?? '')}</time>`;
        }
        item += '</footer>';
        if (showExcerpt) {
            item += `<div class="wp-block-latest-comments__comment-excerpt"><p>${comment.excerpt}</p>\n</div>`;
        }
        return `${item}</article></li>`;
    });
    return `<ol ${wrapper(attrs, 'latest-comments', classes)}>${items.join('')}</ol>`;
});

register('core/navigation', ({ attrs, innerBlocks, context, renderContent }) => {
    // A menu can't show itself, or another navigation block, inside it.
    if (context.ancestors.includes('core/navigation')) {
        return '';
    }
    let items = innerBlocks;
    let label = '';
    if (typeof attrs.ref === 'number' || typeof attrs.ref === 'string') {
        const menu = context.data.navigations[String(attrs.ref)];
        if (!menu) {
            return '';
        }
        items = renderContent(menu.content);
        label = menu.title;
    } else if (!items.trim()) {
        items = renderContent(fallbackNavigation(context.data));
    }
    const layout = (attrs.layout ?? {}) as Record<string, unknown>;
    const classes = [
        typeof layout.justifyContent === 'string' && `items-justified-${layout.justifyContent}`,
        layout.orientation === 'vertical' && 'is-vertical',
        layout.flexWrap === 'nowrap' && 'no-wrap',
    ].filter((c): c is string => Boolean(c));
    const aria = label ? ` aria-label="${esc(label)}"` : '';
    const list = ['wp-block-navigation__container', ...classes, 'wp-block-navigation'].join(' ');
    return `<nav ${wrapper(attrs, 'navigation', classes)}${aria}><ul class="${list}">${items}</ul></nav>`;
});

/**
 * What WordPress shows for a navigation block with no menu: its newest
 * block-editor menu, else the classic menu, else a list of every page.
 */
function fallbackNavigation(data: BlockData): string {
    const ids = Object.keys(data.navigations).map(Number);
    if (ids.length > 0) {
        return data.navigations[String(Math.max(...ids))].content;
    }
    const comment = (attrs: object) =>
        JSON.stringify(attrs).replace(/[<>&-]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`);
    const blocks = (items: BlockData['menu']): string =>
        items
            .map((item) =>
                item.children.length > 0
                    ? `<!-- wp:navigation-submenu ${comment({ label: item.title, url: item.url })} -->${blocks(item.children)}<!-- /wp:navigation-submenu -->`
                    : `<!-- wp:navigation-link ${comment({ label: item.title, url: item.url })} /-->`,
            )
            .join('');
    return data.menu.length > 0 ? blocks(data.menu) : '<!-- wp:page-list /-->';
}

/** Whether a navigation item links to the page being rendered. */
function isActive(attrs: Attributes, context: BlockContext): boolean {
    const kind = string(attrs.kind) || 'post-type';
    return kind === 'post-type' && attrs.id !== undefined && Number(attrs.id) === context.entry?.id;
}

function linkAttributes(attrs: Attributes, active: boolean): string {
    let html = '';
    if (typeof attrs.url === 'string') {
        html += ` href="${esc(attrs.url)}"`;
    }
    if (active) {
        html += ' aria-current="page"';
    }
    if (attrs.opensInNewTab === true) {
        html += ' target="_blank"';
    }
    if (typeof attrs.rel === 'string') {
        html += ` rel="${esc(attrs.rel)}"`;
    } else if (attrs.nofollow === true) {
        html += ' rel="nofollow"';
    }
    if (typeof attrs.title === 'string') {
        html += ` title="${esc(attrs.title)}"`;
    }
    return html;
}

function linkContent(attrs: Attributes): string {
    const description = string(attrs.description);
    return `<span class="wp-block-navigation-item__label">${string(attrs.label)}</span>${description ? `<span class="wp-block-navigation-item__description">${description}</span>` : ''}`;
}

register('core/navigation-link', ({ attrs, innerBlocks, context }) => {
    if (!attrs.label) {
        return '';
    }
    const submenu = innerBlocks.trim() !== '';
    const active = isActive(attrs, context);
    const classes = ['wp-block-navigation-item', submenu && 'has-child', active && 'current-menu-item'];
    let html = `<li ${wrapper(attrs, 'navigation-link', classes)}><a class="wp-block-navigation-item__content"${linkAttributes(attrs, active)}>${linkContent(attrs)}</a>`;
    if (submenu) {
        html += `<span class="wp-block-navigation__submenu-icon">${SUBMENU_ICON}</span><ul class="wp-block-navigation__submenu-container">${innerBlocks}</ul>`;
    }
    return `${html}</li>`;
});

register('core/navigation-submenu', ({ attrs, innerBlocks, context }) => {
    if (!attrs.label) {
        return '';
    }
    const active = isActive(attrs, context);
    // Inside a navigation block, submenus get a toggle, as WordPress gives them when it shows submenu icons.
    const inNavigation = context.ancestors.includes('core/navigation');
    const classes = [
        'wp-block-navigation-item',
        'has-child',
        inNavigation && 'open-on-hover-click',
        active && 'current-menu-item',
    ];
    let html = `<li ${wrapper(attrs, 'navigation-submenu', classes)}`;
    if (innerBlocks.includes('current-menu-item')) {
        html = html.replace(/"$/, ' current-menu-ancestor"');
    }
    const label = esc(string(attrs.label).replace(/<[^>]*>/g, ''));
    html += `><a class="wp-block-navigation-item__content"${linkAttributes(attrs, active)}>${linkContent(attrs)}</a>`;
    if (inNavigation) {
        html += `<button aria-label="${label} submenu" class="wp-block-navigation__submenu-icon wp-block-navigation-submenu__toggle">${SUBMENU_ICON}</button>`;
    }
    if (innerBlocks.trim() !== '') {
        html += `<ul class="wp-block-navigation__submenu-container wp-block-navigation-submenu">${innerBlocks}</ul>`;
    }
    return `${html}</li>`;
});

register('core/home-link', ({ attrs, context }) => {
    const current = context.entry !== null && context.entry.id === context.data.front_page_id;
    const classes = ['wp-block-navigation-item', current && 'current-menu-item'];
    const target = attrs.opensInNewTab === true ? ' target="_blank"' : '';
    const description = string(attrs.description);
    return `<li ${wrapper(attrs, 'home-link', classes)}><a class="wp-block-home-link__content wp-block-navigation-item__content" href="/" rel="home"${target}${current ? ' aria-current="page"' : ''}>${string(attrs.label) || 'Home'}${description ? `<span class="wp-block-navigation-item__description">${description}</span>` : ''}</a></li>`;
});

const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const MONTHS = [
    'January',
    'February',
    'March',
    'April',
    'May',
    'June',
    'July',
    'August',
    'September',
    'October',
    'November',
    'December',
];

/** Formats an ISO 8601 date with a PHP date format, such as WordPress's `F j, Y`. Dates are UTC. */
export function phpDate(format: string, iso: string): string {
    // Dates carry the site's offset, and show its wall-clock time.
    const offset = /([+-])(\d{2}):(\d{2})$/.exec(iso);
    const minutes = offset ? (offset[1] === '-' ? -1 : 1) * (Number(offset[2]) * 60 + Number(offset[3])) : 0;
    const epoch = Date.parse(iso);
    const d = new Date(epoch + minutes * 60_000);
    const pad = (n: number) => String(n).padStart(2, '0');
    const hours12 = d.getUTCHours() % 12 || 12;
    const day = d.getUTCDate();
    const suffix =
        day % 10 === 1 && day !== 11
            ? 'st'
            : day % 10 === 2 && day !== 12
              ? 'nd'
              : day % 10 === 3 && day !== 13
                ? 'rd'
                : 'th';
    const parts: Record<string, string> = {
        d: pad(day),
        D: DAYS[d.getUTCDay()].slice(0, 3),
        j: String(day),
        l: DAYS[d.getUTCDay()],
        N: String(d.getUTCDay() || 7),
        S: suffix,
        w: String(d.getUTCDay()),
        F: MONTHS[d.getUTCMonth()],
        m: pad(d.getUTCMonth() + 1),
        M: MONTHS[d.getUTCMonth()].slice(0, 3),
        n: String(d.getUTCMonth() + 1),
        Y: String(d.getUTCFullYear()),
        y: String(d.getUTCFullYear()).slice(-2),
        a: d.getUTCHours() < 12 ? 'am' : 'pm',
        A: d.getUTCHours() < 12 ? 'AM' : 'PM',
        g: String(hours12),
        G: String(d.getUTCHours()),
        h: pad(hours12),
        H: pad(d.getUTCHours()),
        i: pad(d.getUTCMinutes()),
        s: pad(d.getUTCSeconds()),
        c: iso,
        U: String(Math.floor(epoch / 1000)),
    };
    let out = '';
    for (let i = 0; i < format.length; i++) {
        const char = format[i];
        if (char === '\\' && i + 1 < format.length) {
            out += format[++i];
        } else {
            out += parts[char] ?? char;
        }
    }
    return out;
}

const SEARCH_ICON =
    '<svg class="search-icon" viewBox="0 0 24 24" width="24" height="24"><path d="M13 5c-3.3 0-6 2.7-6 6 0 1.4.5 2.7 1.3 3.7l-3.8 3.8 1.1 1.1 3.8-3.8c1 .8 2.3 1.3 3.7 1.3 3.3 0 6-2.7 6-6S16.3 5 13 5zm0 10.5c-2.5 0-4.5-2-4.5-4.5s2-4.5 4.5-4.5 4.5 2 4.5 4.5-2 4.5-4.5 4.5z"></path></svg>';

// The Search block, as WordPress 7.2 renders it, sending `?s=` to the site's search page.
register('core/search', ({ attrs, context }) => {
    const id = `wp-block-search__input-${context.ids.next++}`;
    const label = string(attrs.label, 'Search');
    const buttonText = string(attrs.buttonText, 'Search');
    const position = string(attrs.buttonPosition, 'button-outside');
    const icon = flag(attrs.buttonUseIcon);
    const button: string | false =
        position === 'no-button' ? false : icon ? 'wp-block-search__icon-button' : 'wp-block-search__text-button';
    const classes = [`wp-block-search__${position}`, button];
    const labelClass = flag(attrs.showLabel, true)
        ? 'wp-block-search__label'
        : 'wp-block-search__label screen-reader-text';
    let inner = `<input class="wp-block-search__input" id="${id}" placeholder="${esc(string(attrs.placeholder))}" value="" type="search" name="s" required />`;
    if (button) {
        inner += `<button aria-label="${esc(buttonText)}" class="wp-block-search__button${icon ? ' has-icon' : ''} wp-element-button" type="submit" >${icon ? SEARCH_ICON : buttonText}</button>`;
    }
    return `<form role="search" method="get" action="/" ${wrapper(attrs, 'search', classes)} ><label class="${labelClass}" for="${id}" >${label}</label><div class="wp-block-search__inside-wrapper" >${inner}</div></form>`;
});
