import { expect, test } from 'vitest';
import type { BlockData, Comment, Listed } from '../types';
import { register, render } from './render';

test('renders saved HTML with inner blocks in place, and no delimiters', () => {
    const content =
        '<!-- wp:test/box --><div class="box"><!-- wp:paragraph --><p>One</p><!-- /wp:paragraph --> | <!-- wp:paragraph --><p>Two</p><!-- /wp:paragraph --></div><!-- /wp:test/box -->';
    expect(render(content)).toEqual({
        html: '<div class="box"><p>One</p> | <p>Two</p></div>',
        unrendered: new Set(),
        css: '',
    });
});

test('leaves out dynamic blocks it has no component for, and names them', () => {
    const rendered = render(
        '<p>Latest:</p><!-- wp:latest-posts {"postsToShow":3} /--><!-- wp:acme/map {"zoom":2} /-->',
    );
    expect(rendered.html).toBe('<p>Latest:</p>');
    expect([...rendered.unrendered]).toEqual(['block core/latest-posts', 'block acme/map']);
});

test('a registered component renders its block, with its attributes and inner blocks', () => {
    register('test/note', ({ attrs, innerBlocks }) => (
        <aside data-tone={String(attrs.tone)} dangerouslySetInnerHTML={{ __html: innerBlocks }} />
    ));
    register('test/upper', ({ html }) => html.toUpperCase());
    expect(
        render(
            '<!-- wp:test/note {"tone":"warm"} --><!-- wp:test/upper --><p>hi</p><!-- /wp:test/upper --><!-- /wp:test/note --><!-- wp:test/note {"tone":"cold"} /-->',
        ),
    ).toEqual({
        html: '<aside data-tone="warm"><P>HI</P></aside><aside data-tone="cold"></aside>',
        unrendered: new Set(),
        css: '',
    });
});

test('core blocks get the classes WordPress 7.2 adds when it renders them', async () => {
    await import('./core');
    // Expected output from WordPress 7.2's do_blocks for the same content.
    expect(
        render(
            '<!-- wp:paragraph --><p>x</p><!-- /wp:paragraph --><!-- wp:group --><div class="wp-block-group"><!-- wp:paragraph --><p>y</p><!-- /wp:paragraph --></div><!-- /wp:group -->',
        ).html,
    ).toBe(
        '<p class="wp-block-paragraph">x</p><div class="wp-block-group is-layout-flow wp-block-group-is-layout-flow"><p class="wp-block-paragraph">y</p></div>',
    );
    expect(render('<!-- wp:heading --><h3 style="text-align:right">Hi</h3><!-- /wp:heading -->').html).toBe(
        '<h3 class="wp-block-heading" style="text-align:right">Hi</h3>',
    );
});

test('blocks with layouts get the classes and CSS WordPress gives them', async () => {
    await import('./core');
    // Hash from WordPress 7.2's wp_unique_id_from_values for this layout, on a theme that sets no block gap.
    const buttons = render(
        '<!-- wp:buttons {"layout":{"type":"flex","justifyContent":"center"}} --><div class="wp-block-buttons"><!-- wp:button --><div class="wp-block-button"><a class="wp-block-button__link">Go</a></div><!-- /wp:button --></div><!-- /wp:buttons -->',
    );
    expect(buttons.html).toBe(
        '<div class="wp-block-buttons is-content-justification-center is-layout-flex wp-container-core-buttons-is-layout-a89b3969 wp-block-buttons-is-layout-flex"><div class="wp-block-button"><a class="wp-block-button__link">Go</a></div></div>',
    );
    expect(buttons.css).toBe('.wp-container-core-buttons-is-layout-a89b3969{justify-content:center;}');

    // A cover's layout goes on the element wrapping its inner blocks, and a layout with nothing to style gets no container class.
    expect(
        render(
            '<!-- wp:cover {"layout":{"type":"constrained"}} --><div class="wp-block-cover"><span class="wp-block-cover__background"></span><div class="wp-block-cover__inner-container"><!-- wp:paragraph --><p>x</p><!-- /wp:paragraph --></div></div><!-- /wp:cover -->',
        ).html,
    ).toBe(
        '<div class="wp-block-cover"><span class="wp-block-cover__background"></span><div class="wp-block-cover__inner-container is-layout-constrained wp-block-cover-is-layout-constrained"><p class="wp-block-paragraph">x</p></div></div>',
    );

    const group = render(
        '<!-- wp:group {"style":{"spacing":{"blockGap":"var:preset|spacing|30"}},"layout":{"type":"flex","orientation":"vertical","verticalAlignment":"bottom"}} --><div class="wp-block-group"></div><!-- /wp:group -->',
    );
    expect(group.html).toMatch(
        /^<div class="wp-block-group is-vertical is-layout-flex wp-container-core-group-is-layout-[0-9a-f]{8} wp-block-group-is-layout-flex">/,
    );
    expect(group.css).toMatch(
        /\{gap:var\(--wp--preset--spacing--30\);flex-direction:column;align-items:flex-start;justify-content:flex-end;\}$/,
    );
});

/** Site content with nothing in it. */
function emptyData(): BlockData {
    return {
        name: '',
        tagline: '',
        front_page_id: null,
        posts: [],
        pages: [],
        authors: {},
        posts_per_page: 10,
        comment_depth: 5,
        comments_newest_first: false,
        categories: [],
        tags: [],
        archives: [],
        comments: [],
        navigations: {},
        menu: [],
    };
}

/** A published post or page, with what a test doesn't name left empty. */
function listing(fields: Partial<Listed> & Pick<Listed, 'id' | 'title' | 'url'>): Listed {
    return {
        type: 'post',
        parent: null,
        menu_order: 0,
        date: null,
        datetime: null,
        timestamp: null,
        excerpt: '',
        words: '',
        author: null,
        categories: [],
        tags: [],
        featured: null,
        comment_count: 0,
        ...fields,
    };
}

test('dynamic blocks render the site content in the markup WordPress 7.2 gives', async () => {
    await import('./dynamic');
    const data: BlockData = {
        name: 'Probe Site',
        tagline: 'REST import probe',
        front_page_id: 7,
        posts: [
            listing({
                id: 10,
                title: 'Zebra',
                url: '/zebra/',
                date: 'December 10, 2026',
                datetime: '2026-12-10T11:36:17+00:00',
                excerpt: 'Hand excerpt',
                words: 'z',
                categories: [2],
            }),
            listing({
                id: 1,
                title: 'Apple',
                url: '/apple/',
                date: 'December 9, 2026',
                datetime: '2026-12-09T08:00:00+00:00',
                words: 'one two three',
                categories: [1],
            }),
        ],
        pages: [
            listing({ id: 9, type: 'page', title: 'About', url: '/about/' }),
            listing({ id: 7, type: 'page', title: 'Home', url: '/' }),
            listing({ id: 31, type: 'page', parent: 9, title: 'Team', url: '/about/team/' }),
        ],
        authors: {},
        posts_per_page: 10,
        comment_depth: 5,
        comments_newest_first: false,
        categories: [
            { id: 3, name: 'Guides', slug: 'guides', url: '/category/guides/', parent: null, count: 0 },
            { id: 2, name: 'News', slug: 'news', url: '/category/news/', parent: null, count: 1 },
        ],
        tags: [],
        archives: [{ label: 'December 2026', url: '/2026/12/', count: 2 }],
        comments: [],
        navigations: {},
        menu: [],
    };
    const entry = { id: 31, kind: 'page', title: 'Team', url: '/about/team/', date: null, datetime: null };
    const html = (content: string) => render(content, { data, entry }).html;

    // Expected output from WordPress 7.2 for the same content and site, with its URLs made relative.
    expect(
        html(
            '<!-- wp:latest-posts {"postsToShow":1,"order":"asc","orderBy":"title","displayPostDate":true,"displayPostContent":true} /-->',
        ),
    ).toBe(
        '<ul class="wp-block-latest-posts__list has-dates wp-block-latest-posts is-layout-flow wp-block-latest-posts-is-layout-flow"><li><a class="wp-block-latest-posts__post-title" href="/apple/">Apple</a><time datetime="2026-12-09T08:00:00+00:00" class="wp-block-latest-posts__post-date">December 9, 2026</time><div class="wp-block-latest-posts__post-excerpt">one two three</div></li>\n</ul>',
    );
    expect(html('<!-- wp:categories {"showPostCounts":true,"showEmpty":true} /-->')).toBe(
        '<ul class="wp-block-categories-list wp-block-categories-taxonomy-category wp-block-categories">\t<li class="cat-item cat-item-3"><a href="/category/guides/">Guides</a> (0)\n</li>\n\t<li class="cat-item cat-item-2"><a href="/category/news/">News</a> (1)\n</li>\n</ul>',
    );
    expect(html('<!-- wp:archives {"showPostCounts":true} /-->')).toBe(
        '<ul class="wp-block-archives-list wp-block-archives">\t<li><a href=\'/2026/12/\'>December 2026</a>&nbsp;(2)</li>\n</ul>',
    );
    // In a navigation block, the page list marks the current page and its ancestors, and child pages open as submenus.
    expect(html('<!-- wp:navigation {"overlayMenu":"never"} --><!-- wp:page-list /--><!-- /wp:navigation -->')).toBe(
        '<nav class="wp-block-navigation is-layout-flex wp-block-navigation-is-layout-flex"><ul class="wp-block-navigation__container wp-block-navigation"><ul class="wp-block-page-list"><li class="wp-block-pages-list__item current-menu-ancestor has-child wp-block-navigation-item open-on-hover-click"><a class="wp-block-pages-list__item__link wp-block-navigation-item__content" href="/about/">About</a><button aria-label="About submenu" class="wp-block-navigation__submenu-icon wp-block-navigation-submenu__toggle" aria-expanded="false"><svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true" focusable="false"><path d="M1.50002 4L6.00002 8L10.5 4" stroke-width="1.5"></path></svg></button><ul class="wp-block-navigation__submenu-container"><li class="wp-block-pages-list__item current-menu-item wp-block-navigation-item open-on-hover-click"><a class="wp-block-pages-list__item__link wp-block-navigation-item__content" href="/about/team/" aria-current="page">Team</a></li></ul></li><li class="wp-block-pages-list__item wp-block-navigation-item open-on-hover-click menu-item-home"><a class="wp-block-pages-list__item__link wp-block-navigation-item__content" href="/">Home</a></li></ul></ul></nav>',
    );
});

test('a Query Loop renders its posts a page at a time, in the markup WordPress 7.2 gives', async () => {
    await import('./query');
    const data: BlockData = {
        name: 'Probe Site',
        tagline: '',
        front_page_id: null,
        posts: [
            listing({
                id: 10,
                title: 'Zebra',
                url: '/zebra/',
                timestamp: 200,
                excerpt: 'Hand excerpt',
                categories: [2],
                tags: [4],
                featured: {
                    url: '/uploads/z.png',
                    alt: 'A zebra',
                    width: 800,
                    height: 400,
                    srcset: '/uploads/z.png 800w, /uploads/z-300x150.png 300w',
                    sizes: '(max-width: 800px) 100vw, 800px',
                    priority: false,
                },
            }),
            listing({ id: 1, title: 'Apple', url: '/apple/', timestamp: 100, words: 'one two three', categories: [1] }),
            listing({ id: 5, title: 'Child', url: '/child/', timestamp: 50, categories: [6] }),
        ],
        pages: [],
        authors: {},
        posts_per_page: 10,
        comment_depth: 5,
        comments_newest_first: false,
        categories: [
            { id: 2, name: 'News', slug: 'news', url: '/category/news/', parent: null, count: 1 },
            { id: 6, name: 'Local', slug: 'local', url: '/category/news/local/', parent: 2, count: 1 },
            {
                id: 1,
                name: 'Uncategorized',
                slug: 'uncategorized',
                url: '/category/uncategorized/',
                parent: null,
                count: 1,
            },
        ],
        tags: [{ id: 4, name: 'laravel', slug: 'laravel', url: '/tag/laravel/', parent: null, count: 1 }],
        archives: [],
        comments: [],
        navigations: {},
        menu: [],
    };
    const entry = { id: 50, kind: 'page', title: 'News', url: '/news/', date: null, datetime: null };
    // One post a page, newest first, from News and Uncategorized but not News's subcategory.
    const content =
        '<!-- wp:query {"queryId":1,"query":{"perPage":1,"postType":"post","order":"desc","orderBy":"date","inherit":false,"taxQuery":{"category":[2,1]}}} --><div class="wp-block-query"><!-- wp:post-template --><!-- wp:post-featured-image {"isLink":true} /--><!-- wp:post-title {"isLink":true} /--><!-- wp:post-terms {"term":"category"} /--><!-- wp:post-excerpt {"moreText":"Read more","excerptLength":2} /--><!-- /wp:post-template --><!-- wp:query-pagination --><!-- wp:query-pagination-previous /--><!-- wp:query-pagination-numbers /--><!-- wp:query-pagination-next /--><!-- /wp:query-pagination --><!-- wp:query-no-results --><p>None.</p><!-- /wp:query-no-results --></div><!-- /wp:query -->';

    const paginated = new Map<string, number>();
    expect(render(content, { data, entry, paginated }).html).toBe(
        '<div class="wp-block-query is-layout-flow wp-block-query-is-layout-flow"><ul class="wp-block-post-template is-layout-flow wp-block-post-template-is-layout-flow"><li class="wp-block-post post-10 post type-post status-publish format-standard has-post-thumbnail hentry category-news tag-laravel"><figure class="wp-block-post-featured-image"><a href="/zebra/" target="_self" ><img width="800" height="400" src="/uploads/z.png" class="attachment-post-thumbnail size-post-thumbnail wp-post-image" alt="Zebra" style="object-fit:cover;" srcset="/uploads/z.png 800w, /uploads/z-300x150.png 300w" sizes="(max-width: 800px) 100vw, 800px" /></a></figure><h2 class="wp-block-post-title"><a href="/zebra/" target="_self" >Zebra</a></h2><div class="taxonomy-category wp-block-post-terms"><a href="/category/news/" rel="tag">News</a></div><div class="wp-block-post-excerpt"><p class="wp-block-post-excerpt__excerpt">Hand excerpt</p><p class="wp-block-post-excerpt__more-text"><a class="wp-block-post-excerpt__more-link" href="/zebra/">Read more</a></p></div></li></ul><nav class="wp-block-query-pagination is-layout-flex wp-block-query-pagination-is-layout-flex" aria-label="Pagination"><div class="wp-block-query-pagination-numbers"><span aria-current="page" class="page-numbers current">1</span>\n<a class="page-numbers" href="/news/?query-1-page=2">2</a></div><a href="/news/?query-1-page=2" class="wp-block-query-pagination-next">Next Page</a></nav></div>',
    );
    expect([...paginated]).toEqual([['query-1-page', 2]]);

    const second = render(content, { data, entry, pageOf: { 'query-1-page': 2 } }).html;
    expect(second).toContain(
        '<li class="wp-block-post post-1 post type-post status-publish format-standard hentry category-uncategorized">',
    );
    expect(second).toContain('<p class="wp-block-post-excerpt__excerpt">one two&hellip;</p>');
    expect(second).toContain('<a href="/news/" class="wp-block-query-pagination-previous">Previous Page</a>');
    expect(second).not.toContain('pagination-next');

    expect(
        render(content.replace('"category":[2,1]', '"category":[3]'), { data, entry }).html.replace(/<[^>]*>/g, ''),
    ).toBe('None.');
});

test('the Search block renders the form WordPress 7.2 gives, numbering its inputs on each page from 1', async () => {
    await import('./dynamic');
    // Expected output from WordPress 7.2, with its action made relative and its IDs counted from 1.
    const content =
        '<!-- wp:search {"label":"Search","buttonText":"Search"} /--><!-- wp:search {"label":"Find","showLabel":false,"placeholder":"Search posts…","buttonText":"Go","buttonPosition":"button-inside"} /--><!-- wp:search {"label":"Search","buttonText":"Search","buttonPosition":"no-button"} /-->';
    const expected =
        '<form role="search" method="get" action="/" class="wp-block-search__button-outside wp-block-search__text-button wp-block-search" ><label class="wp-block-search__label" for="wp-block-search__input-1" >Search</label><div class="wp-block-search__inside-wrapper" ><input class="wp-block-search__input" id="wp-block-search__input-1" placeholder="" value="" type="search" name="s" required /><button aria-label="Search" class="wp-block-search__button wp-element-button" type="submit" >Search</button></div></form>' +
        '<form role="search" method="get" action="/" class="wp-block-search__button-inside wp-block-search__text-button wp-block-search" ><label class="wp-block-search__label screen-reader-text" for="wp-block-search__input-2" >Find</label><div class="wp-block-search__inside-wrapper" ><input class="wp-block-search__input" id="wp-block-search__input-2" placeholder="Search posts…" value="" type="search" name="s" required /><button aria-label="Go" class="wp-block-search__button wp-element-button" type="submit" >Go</button></div></form>' +
        '<form role="search" method="get" action="/" class="wp-block-search__no-button wp-block-search" ><label class="wp-block-search__label" for="wp-block-search__input-3" >Search</label><div class="wp-block-search__inside-wrapper" ><input class="wp-block-search__input" id="wp-block-search__input-3" placeholder="" value="" type="search" name="s" required /></div></form>';
    expect(render(content).html).toBe(expected);
    // A second render gives the same HTML, so an unchanged page isn't purged.
    expect(render(content).html).toBe(expected);
});

test('the Comment Template threads comments in the markup WordPress 7.2 gives', async () => {
    await import('./comments');
    const comment = (id: number, parent: number | null, author: string, extra: Partial<Comment> = {}): Comment => ({
        id,
        parent,
        author_name: author,
        author_url: '',
        author_login: null,
        by_post_author: false,
        date: 'November 21, 2026',
        datetime: `2026-11-21T0${id}:00:00+13:00`,
        html: `<p>By ${author}.</p>\n`,
        ...extra,
    });
    const comments = [
        comment(4, null, 'Ana', { author_url: 'https://ana.example' }),
        comment(5, 4, 'Ben'),
        comment(6, 5, 'admin', { author_login: 'admin', by_post_author: true }),
        comment(7, null, 'Cy'),
    ];
    const entry = {
        id: 43,
        kind: 'post',
        title: 'Comment blocks',
        url: '/comment-blocks/',
        date: null,
        datetime: null,
        comments,
    };
    const content =
        '<!-- wp:comments --><div class="wp-block-comments"><!-- wp:comments-title {"level":3} /--><!-- wp:comment-template --><!-- wp:comment-author-name /--><!-- wp:comment-date /--><!-- wp:comment-content /--><!-- wp:comment-reply-link /--><!-- /wp:comment-template --><!-- wp:post-comments-form /--></div><!-- /wp:comments -->';
    const li = (id: number, classes: string, name: string, body: string) =>
        `<li id="comment-${id}" class="${classes}"><div class="wp-block-comment-author-name">${name}</div><div class="wp-block-comment-date"><time datetime="2026-11-21T0${id}:00:00+13:00"><a href="/comment-blocks/#comment-${id}">November 21, 2026</a></time></div><div class="wp-block-comment-content"><p>By ${body}.</p>\n</div>`;
    const ana = li(
        4,
        'comment even thread-even depth-1',
        '<a rel="external nofollow ugc" href="https://ana.example" target="_self" >Ana</a>',
        'Ana',
    );
    const ben = (depth: number) => li(5, `comment odd alt depth-${depth}`, 'Ben', 'Ben');
    const admin = (depth: number) =>
        li(6, `comment byuser comment-author-admin bypostauthor even depth-${depth}`, 'admin', 'admin');
    const cy = li(7, 'comment odd alt thread-odd thread-alt depth-1', 'Cy', 'Cy');
    const title = '<h3 id="comments" class="wp-block-comments-title">4 responses to &#8220;Comment blocks&#8221;</h3>';

    // Expected output from WordPress 7.2 for the same comments, with its URLs made relative.
    const deep = render(content, { data: { ...emptyData(), comment_depth: 5 }, entry });
    expect(deep.html).toBe(
        `<div class="wp-block-comments">${title}<ol class="wp-block-comment-template">${ana}<ol>${ben(2)}<ol>${admin(3)}</li></ol></li></ol></li>${cy}</li></ol></div>`,
    );
    // An entry that doesn't take comments has no form, as in WordPress.
    expect([...deep.unrendered]).toEqual([]);
    // One that does has WordPress's form, posting to the CMS.
    const open = render(content, {
        data: emptyData(),
        entry: { ...entry, respond: { action: '/-/comments', entry: 43, url: '/comment-blocks/', required: true } },
    }).html;
    // While the entry takes comments, each comment has WordPress 7.2's reply link (as Yoast writes its URL).
    const reply = (id: number, name: string) =>
        `<div class="wp-block-comment-reply-link"><a rel="nofollow" class="comment-reply-link" href="#comment-${id}" data-commentid="${id}" data-postid="43" data-belowelement="comment-${id}" data-respondelement="respond" data-replyto="Reply to ${name}" aria-label="Reply to ${name}">Reply</a></div>`;
    for (const [id, name] of [
        [4, 'Ana'],
        [5, 'Ben'],
        [6, 'admin'],
        [7, 'Cy'],
    ] as const) {
        expect(open).toContain(reply(id, name));
    }
    // Comments already at the deepest level take no replies.
    const shallow = render(content, {
        data: { ...emptyData(), comment_depth: 2 },
        entry: { ...entry, respond: { action: '/-/comments', entry: 43, url: '/comment-blocks/', required: true } },
    }).html;
    expect(shallow).toContain(reply(4, 'Ana'));
    expect(shallow).not.toContain(reply(5, 'Ben'));
    expect(shallow).not.toContain(reply(6, 'admin'));
    expect(open).toContain(
        '<div id="respond" class="comment-respond wp-block-post-comments-form"><h3 id="reply-title" class="comment-reply-title">Leave a Reply <small><a rel="nofollow" id="cancel-comment-reply-link" href="/comment-blocks/#respond" style="display:none;">Cancel reply</a></small></h3><form action="/-/comments" method="post" id="commentform" class="comment-form">',
    );
    expect(open).toContain('<input type="hidden" name="comment_post_ID" value="43" id="comment_post_ID" />');
    // Two levels deep, Ben's reply follows inside Ben's comment, at Ben's depth.
    expect(render(content, { data: { ...emptyData(), comment_depth: 2 }, entry }).html).toContain(
        `${ana}<ol>${ben(2)}${admin(2)}</li></li></ol></li>${cy}</li>`,
    );
});
