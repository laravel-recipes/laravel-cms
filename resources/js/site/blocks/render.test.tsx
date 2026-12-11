import { expect, test } from 'vitest';
import type { BlockData } from '../types';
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

test('dynamic blocks render the site content in the markup WordPress 7.2 gives', async () => {
    await import('./dynamic');
    const data: BlockData = {
        name: 'Probe Site',
        tagline: 'REST import probe',
        front_page_id: 7,
        posts: [
            {
                id: 10,
                title: 'Zebra',
                url: '/zebra/',
                date: 'December 10, 2026',
                datetime: '2026-12-10T11:36:17+00:00',
                excerpt: 'Hand excerpt',
                words: 'z',
                categories: [2],
            },
            {
                id: 1,
                title: 'Apple',
                url: '/apple/',
                date: 'December 9, 2026',
                datetime: '2026-12-09T08:00:00+00:00',
                excerpt: '',
                words: 'one two three',
                categories: [1],
            },
        ],
        pages: [
            { id: 9, parent: null, title: 'About', url: '/about/' },
            { id: 7, parent: null, title: 'Home', url: '/' },
            { id: 31, parent: 9, title: 'Team', url: '/about/team/' },
        ],
        categories: [
            { id: 3, name: 'Guides', url: '/category/guides/', parent: null, count: 0 },
            { id: 2, name: 'News', url: '/category/news/', parent: null, count: 1 },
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
