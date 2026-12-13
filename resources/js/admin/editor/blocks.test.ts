// @vitest-environment happy-dom
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { getSchema } from '@tiptap/core';
import { Fragment } from '@tiptap/pm/model';
import { describe, expect, test } from 'vite-plus/test';
import { toContent, toDocument } from './blocks';
import { extensions } from './extensions';

const schema = getSchema(extensions);
const roundTrip = (content: string) => toContent(schema.nodeFromJSON(toDocument(content, schema)));
const types = (content: string) => (toDocument(content, schema).content ?? []).map((node) => node.type);

// Gutenberg's block fixtures, which `npm run fixtures` downloads.
const fixtures = join(process.cwd(), 'storage/fixtures/gutenberg/blocks');
const names = readdirSync(fixtures)
    .filter((file) => file.endsWith('.serialized.html'))
    .map((file) => file.replace(/\.serialized\.html$/, ''));
const serialized = (name: string) => readFileSync(join(fixtures, `${name}.serialized.html`), 'utf8').trim();

describe('opening and saving changes no block', () => {
    test.each(names)('%s', (name) => {
        const content = readFileSync(join(fixtures, `${name}.html`), 'utf8');
        expect(roundTrip(content)).toBe(content);
    });
});

// Gutenberg's own output for the blocks the editor edits. Each must open as editable blocks, which
// means writing it back gives the same text. One doesn't: its link has `rel` before `href`, and
// the editor writes a link's attributes in one order, so that block stays locked.
const known = names.filter((name) =>
    /^core__(paragraph|heading|list|list-item|quote|separator|code)(__|_|$)/.test(name),
);

test("Gutenberg's output for the blocks the editor knows opens as editable blocks", () => {
    const locked = known.filter((name) => types(serialized(name)).includes('wpLocked'));
    expect(known.length).toBe(30);
    expect(locked).toEqual(['core__list__deprecated-v1-nested']);
});

test('edited blocks are written as WordPress writes them, and untouched ones stay as they were', () => {
    const content =
        '<!-- wp:paragraph {"className":"intro"} -->\n<p class="intro">Hello <strong>there</strong>.</p>\n<!-- /wp:paragraph -->\n\n' +
        '<!-- wp:gallery {"ids":[1,2]} -->\n<figure class="wp-block-gallery">  odd   spacing </figure>\n<!-- /wp:gallery -->\n\n' +
        '<!-- wp:list -->\n<ul class="wp-block-list"><!-- wp:list-item -->\n<li>One</li>\n<!-- /wp:list-item --></ul>\n<!-- /wp:list -->\n';
    const doc = schema.nodeFromJSON(toDocument(content, schema));
    expect(doc.child(1).type.name).toBe('wpLocked');

    // Edit the paragraph's text, make the list ordered, and add a heading at the end.
    const [paragraph, gallery, list] = [doc.child(0), doc.child(1), doc.child(2)];
    const edited = doc.copy(
        Fragment.fromArray([
            paragraph.copy(Fragment.from(schema.text('Goodbye & thanks.'))),
            gallery,
            schema.nodes.orderedList.create(list.attrs, list.content),
            schema.nodes.heading.create({ level: 3 }, schema.text('Next')),
        ]),
    );
    expect(toContent(edited)).toBe(
        '<!-- wp:paragraph {"className":"intro"} -->\n<p class="intro">Goodbye &amp; thanks.</p>\n<!-- /wp:paragraph -->\n\n' +
            '<!-- wp:gallery {"ids":[1,2]} -->\n<figure class="wp-block-gallery">  odd   spacing </figure>\n<!-- /wp:gallery -->\n\n' +
            '<!-- wp:list {"ordered":true} -->\n<ol class="wp-block-list"><!-- wp:list-item -->\n<li>One</li>\n<!-- /wp:list-item --></ol>\n<!-- /wp:list -->\n\n' +
            '<!-- wp:heading {"level":3} -->\n<h3 class="wp-block-heading">Next</h3>\n<!-- /wp:heading -->\n',
    );
});

test("WordPress's sample page opens as editable blocks, whitespace inside its quotes and all", () => {
    const quote =
        '<!-- wp:quote -->\n<blockquote class="wp-block-quote">\n<!-- wp:paragraph -->\n<p>Hi there!</p>\n<!-- /wp:paragraph -->\n</blockquote>\n<!-- /wp:quote -->';
    const content = `<!-- wp:paragraph -->\n<p>This is an example page.</p>\n<!-- /wp:paragraph -->\n\n${quote}\n`;
    expect(types(content)).toEqual(['paragraph', 'blockquote']);
    expect(roundTrip(content)).toBe(content);
});

test('classic content without blocks is kept as one locked block', () => {
    const classic = '<p>Written in the classic editor.</p>\n\n<p>Two paragraphs.</p>';
    expect(types(classic)).toEqual(['wpLocked']);
    expect(roundTrip(classic)).toBe(classic);
});
