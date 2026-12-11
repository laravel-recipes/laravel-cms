import { expect, test } from 'vitest';
import { register, render } from './render';

test('renders saved HTML with inner blocks in place, and no delimiters', () => {
    const content =
        '<!-- wp:group --><div class="wp-block-group"><!-- wp:paragraph --><p>One</p><!-- /wp:paragraph --> | <!-- wp:paragraph --><p>Two</p><!-- /wp:paragraph --></div><!-- /wp:group -->';
    expect(render(content)).toEqual({
        html: '<div class="wp-block-group"><p>One</p> | <p>Two</p></div>',
        unrendered: new Set(),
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
