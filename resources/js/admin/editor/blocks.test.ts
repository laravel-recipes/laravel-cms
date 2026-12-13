// @vitest-environment happy-dom
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { Editor, getSchema } from '@tiptap/core';
import { Fragment } from '@tiptap/pm/model';
import { afterEach, describe, expect, test } from 'vite-plus/test';
import { load, toContent, toDocument } from './blocks';
import { colorMark, colorsOf, extensions, insertable, slashQuery } from './extensions';

const schema = getSchema(extensions);
const roundTrip = (content: string) => toContent(schema.nodeFromJSON(toDocument(content, schema)));
const types = (content: string) => (toDocument(content, schema).content ?? []).map((node) => node.type);

// Editors a test opens through a helper, destroyed after it. A live ProseMirror view flushes its
// DOM observer 20ms after a change, and if that runs after the test environment is torn down,
// it throws because `document` is gone.
const opened: Editor[] = [];
const open = (editor: Editor) => (opened.push(editor), editor);
afterEach(() => opened.splice(0).forEach((editor) => editor.destroy()));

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

test("Gutenberg's image blocks open as editable images, except a caption bound to other data", () => {
    const images = names.filter((name) => /^core__image(__|$)/.test(name));
    const locked = images.filter((name) => types(serialized(name)).includes('wpLocked'));
    expect(images.length).toBe(17);
    expect(locked).toEqual(['core__image__caption-block-bindings']);
});

test('an edited or inserted image is written as WordPress writes it', () => {
    const up = 'https://acme.test/wp-content/uploads/2026/12';
    const content =
        `<!-- wp:image {"id":46,"sizeSlug":"large","linkDestination":"media","className":"framed"} -->\n` +
        `<figure class="wp-block-image size-large framed"><a href="${up}/photo.jpg"><img src="${up}/photo-1024x682.jpg" alt="A photo" class="wp-image-46"/></a><figcaption class="wp-element-caption">A <em>photo</em> at dusk &amp; dawn</figcaption></figure>\n` +
        `<!-- /wp:image -->`;
    const doc = schema.nodeFromJSON(toDocument(content, schema));
    expect(doc.child(0).attrs).toMatchObject({ id: 46, alt: 'A photo', sizeSlug: 'large' });
    expect(doc.child(0).textContent).toBe('A photo at dusk & dawn');

    // Show it at medium size with new alternative text, keeping its caption, then add two more images.
    const image = doc.child(0);
    const edited = doc.copy(
        Fragment.fromArray([
            image.type.create(
                {
                    ...image.attrs,
                    url: `${up}/photo-300x200.jpg`,
                    sizeSlug: 'medium',
                    alt: 'A "big" photo',
                },
                image.content,
            ),
            schema.nodes.wpImage.create({ id: 47, url: `${up}/wide.png`, alt: '', sizeSlug: 'full' }),
            // A third with a caption typed in, bold and linked.
            schema.nodes.wpImage.create({ id: 48, url: `${up}/tall.png`, alt: '', sizeSlug: 'full' }, [
                schema.text('By '),
                schema.text('Ed', [
                    schema.marks.bold.create(),
                    schema.marks.link.create({ href: 'https://acme.test/' }),
                ]),
                schema.text(' & co'),
            ]),
        ]),
    );
    expect(toContent(edited)).toBe(
        `<!-- wp:image {"id":46,"sizeSlug":"medium","linkDestination":"media","className":"framed"} -->\n` +
            `<figure class="wp-block-image size-medium framed"><a href="${up}/photo.jpg"><img src="${up}/photo-300x200.jpg" alt="A &quot;big&quot; photo" class="wp-image-46"/></a><figcaption class="wp-element-caption">A <em>photo</em> at dusk &amp; dawn</figcaption></figure>\n` +
            `<!-- /wp:image -->\n\n` +
            `<!-- wp:image {"id":47,"sizeSlug":"full","linkDestination":"none"} -->\n` +
            `<figure class="wp-block-image size-full"><img src="${up}/wide.png" alt="" class="wp-image-47"/></figure>\n` +
            `<!-- /wp:image -->\n\n` +
            `<!-- wp:image {"id":48,"sizeSlug":"full","linkDestination":"none"} -->\n` +
            `<figure class="wp-block-image size-full"><img src="${up}/tall.png" alt="" class="wp-image-48"/><figcaption class="wp-element-caption">By <a href="https://acme.test/"><strong>Ed</strong></a> &amp; co</figcaption></figure>\n` +
            `<!-- /wp:image -->`,
    );
});

test("WordPress's text formats open as editable in paragraphs and captions, and save as they were", () => {
    const text = 'H<sub>2</sub>O, x<sup>2</sup>, <s>old</s>, <code>npm run</code> and <kbd>Ctrl</kbd>';
    const content =
        `<!-- wp:paragraph -->\n<p>${text}</p>\n<!-- /wp:paragraph -->\n\n` +
        `<!-- wp:image {"id":46,"sizeSlug":"full","linkDestination":"none"} -->\n` +
        `<figure class="wp-block-image size-full"><img src="/a.jpg" alt="" class="wp-image-46"/><figcaption class="wp-element-caption">${text}</figcaption></figure>\n` +
        `<!-- /wp:image -->`;
    expect(types(content)).toEqual(['paragraph', 'wpImage']);
    const doc = schema.nodeFromJSON(toDocument(content, schema));
    expect(
        doc
            .child(1)
            .child(1)
            .marks.map((mark) => mark.type.name),
    ).toEqual(['sub']);
    expect(roundTrip(content)).toBe(content);
});

test('the inserter adds a block after the current one, or in place of an empty paragraph', () => {
    const gallery =
        '<!-- wp:gallery {"ids":[1,2]} -->\n<figure class="wp-block-gallery"></figure>\n<!-- /wp:gallery -->';
    const editor = new Editor({
        extensions,
        content: toDocument(`${gallery}\n\n<!-- wp:paragraph -->\n<p></p>\n<!-- /wp:paragraph -->`, schema),
    });
    const block = (title: string) => insertable.find((b) => b.title === title)!.content;

    // A heading after the selected locked block, then a list in place of the empty paragraph.
    editor.chain().setNodeSelection(0).insertBlock(block('Heading')).insertContent('Next').run();
    editor
        .chain()
        .setTextSelection(editor.state.doc.content.size - 1)
        .insertBlock(block('List'))
        .insertContent('One')
        .run();
    expect(editor.state.doc.childCount).toBe(3);
    expect(toContent(editor.state.doc)).toBe(
        `${gallery}\n\n` +
            '<!-- wp:heading -->\n<h2 class="wp-block-heading">Next</h2>\n<!-- /wp:heading -->\n\n' +
            '<!-- wp:list -->\n<ul class="wp-block-list"><!-- wp:list-item -->\n<li>One</li>\n<!-- /wp:list-item --></ul>\n<!-- /wp:list -->',
    );
    editor.destroy();
});

test('the slash inserter opens only for a slash alone in a paragraph, and its block replaces the paragraph', () => {
    const paragraph = (text: string) => `<!-- wp:paragraph -->\n<p>${text}</p>\n<!-- /wp:paragraph -->`;
    const at = (content: string, offset = 0) => {
        const editor = open(new Editor({ extensions, content: toDocument(content, schema) }));
        editor.commands.setTextSelection(editor.state.doc.content.size - 1 - offset);
        return editor;
    };
    expect(slashQuery(at(paragraph('/hea')).state)?.query).toBe('hea');
    expect(slashQuery(at(paragraph('/')).state)?.query).toBe('');
    expect(slashQuery(at(paragraph('See /hea')).state)).toBeNull();
    expect(slashQuery(at(paragraph('/hea ding')).state)).toBeNull();
    expect(slashQuery(at(paragraph('/hea'), 1).state)).toBeNull();
    expect(
        slashQuery(at('<!-- wp:heading -->\n<h2 class="wp-block-heading">/hea</h2>\n<!-- /wp:heading -->').state),
    ).toBeNull();

    const editor = at(`${paragraph('Intro')}\n\n${paragraph('/quo')}`);
    const slash = slashQuery(editor.state)!;
    const quote = insertable.find((block) => block.title === 'Quote')!.content;
    editor.chain().deleteRange(slash).insertBlock(quote).insertContent('Said').run();
    expect(toContent(editor.state.doc)).toBe(
        `${paragraph('Intro')}\n\n` +
            '<!-- wp:quote -->\n<blockquote class="wp-block-quote"><!-- wp:paragraph -->\n<p>Said</p>\n<!-- /wp:paragraph --></blockquote>\n<!-- /wp:quote -->',
    );
});

test('underline and text and highlight colors open as editable and save as WordPress writes them', () => {
    const text =
        '<span style="text-decoration: underline;">Under</span>, ' +
        '<mark style="background-color:rgba(0, 0, 0, 0);color:#cf2e2e" class="has-inline-color">red</mark>, ' +
        '<mark style="background-color:rgba(0, 0, 0, 0)" class="has-inline-color has-vivid-cyan-blue-color">blue</mark> and ' +
        '<strong><mark style="background-color:#fcb900" class="has-inline-color">lit</mark></strong>';
    const content =
        `<!-- wp:paragraph -->\n<p>${text}</p>\n<!-- /wp:paragraph -->\n\n` +
        `<!-- wp:image {"id":46,"sizeSlug":"full","linkDestination":"none"} -->\n` +
        `<figure class="wp-block-image size-full"><img src="/a.jpg" alt="" class="wp-image-46"/><figcaption class="wp-element-caption">${text}</figcaption></figure>\n` +
        `<!-- /wp:image -->`;
    expect(types(content)).toEqual(['paragraph', 'wpImage']);
    expect(roundTrip(content)).toBe(content);

    // Another span style isn't underline, so its block stays locked rather than losing it.
    expect(
        types('<!-- wp:paragraph -->\n<p><span style="font-size:2em">Big</span></p>\n<!-- /wp:paragraph -->'),
    ).toEqual(['wpLocked']);

    // Picking colors writes what WordPress's color popover writes.
    expect(colorMark({ color: '#cf2e2e', slug: null, background: null })).toEqual({
        style: 'background-color:rgba(0, 0, 0, 0);color:#cf2e2e',
        class: 'has-inline-color',
    });
    expect(colorMark({ color: '#000000', slug: null, background: '#fcb900' })?.style).toBe(
        'background-color:#fcb900;color:#000000',
    );
    expect(colorMark({ color: null, slug: null, background: null })).toBeNull();
    // Changing only the highlight keeps a palette text color.
    const palette = colorsOf({
        style: 'background-color:rgba(0, 0, 0, 0)',
        class: 'has-inline-color has-vivid-cyan-blue-color',
    });
    expect(palette).toEqual({ color: null, slug: 'vivid-cyan-blue', background: null });
    expect(colorMark({ ...palette, background: '#fcb900' })).toEqual({
        style: 'background-color:#fcb900',
        class: 'has-inline-color has-vivid-cyan-blue-color',
    });
});

test('moving and deleting blocks keeps every other block and the text between blocks in place', () => {
    const p = (text: string) => `<!-- wp:paragraph -->\n<p>${text}</p>\n<!-- /wp:paragraph -->`;
    const list =
        '<!-- wp:list -->\n<ul class="wp-block-list"><!-- wp:list-item -->\n<li>Item</li>\n<!-- /wp:list-item --></ul>\n<!-- /wp:list -->';
    const gallery = '<!-- wp:gallery {"ids":[1]} -->\n<figure class="wp-block-gallery"></figure>\n<!-- /wp:gallery -->';
    // Only one blank line between the list and the gallery, and a newline at the end, as some sites have.
    const content = `${p('One')}\n\n${list}\n${gallery}\n\n${p('Two')}\n`;
    const editor = new Editor({ extensions, content: toDocument(content, schema) });
    const cursorIn = (text: string) => {
        let found = 0;
        editor.state.doc.descendants((node, pos) => {
            if (!found && node.isText && node.text === text) found = pos + 1;
        });
        editor.commands.setTextSelection(found);
    };

    // From inside the list item, the whole list moves above the first paragraph.
    cursorIn('Item');
    expect(editor.commands.moveBlock(-1)).toBe(true);
    expect(editor.commands.moveBlock(-1)).toBe(false);
    expect(editor.state.selection.$from.parent.textContent).toBe('Item');
    expect(toContent(editor.state.doc)).toBe(`${list}\n\n${p('One')}\n${gallery}\n\n${p('Two')}\n`);

    // The selected locked block moves down past the last paragraph.
    editor.commands.setNodeSelection(editor.state.doc.child(0).nodeSize + editor.state.doc.child(1).nodeSize);
    expect(editor.commands.moveBlock(1)).toBe(true);
    expect(toContent(editor.state.doc)).toBe(`${list}\n\n${p('One')}\n${p('Two')}\n\n${gallery}\n`);

    // Deleting the first and the last block keeps the content's start and end.
    cursorIn('Item');
    editor.commands.deleteBlock();
    expect(editor.state.selection.$from.parent.textContent).toBe('One');
    editor.commands.setNodeSelection(editor.state.doc.content.size - editor.state.doc.lastChild!.nodeSize);
    editor.commands.deleteBlock();
    expect(toContent(editor.state.doc)).toBe(`${p('One')}\n${p('Two')}\n`);

    // Deleting everything leaves an empty paragraph to type in.
    editor.commands.deleteBlock();
    editor.commands.deleteBlock();
    expect(editor.state.doc.childCount).toBe(1);
    expect(toContent(editor.state.doc)).toBe('');
    editor.destroy();
});

test('a block dragged across several others leaves the text between blocks in its place', () => {
    const p = (text: string) => `<!-- wp:paragraph -->\n<p>${text}</p>\n<!-- /wp:paragraph -->`;
    const content = `${p('A')}\n\n${p('B')}\n${p('C')}\n\n${p('D')}\n`;
    const editor = new Editor({ extensions, content: toDocument(content, schema) });
    editor.commands.setTextSelection(2);
    expect(editor.commands.moveBlockTo(0, 3)).toBe(true);
    expect(toContent(editor.state.doc)).toBe(`${p('B')}\n\n${p('C')}\n${p('D')}\n\n${p('A')}\n`);
    expect(editor.state.selection.$from.parent.textContent).toBe('A');
    expect(editor.commands.moveBlockTo(3, 1)).toBe(true);
    expect(toContent(editor.state.doc)).toBe(`${p('B')}\n\n${p('A')}\n${p('C')}\n\n${p('D')}\n`);
    expect(editor.commands.moveBlockTo(1, 4)).toBe(false);
    editor.destroy();
});

test('undo takes back edits but never the content the editor opened with', () => {
    const content = '<!-- wp:paragraph -->\n<p>Hello</p>\n<!-- /wp:paragraph -->';
    const editor = new Editor({ extensions });
    load(editor, content);
    expect(editor.can().undo()).toBe(false);
    expect(editor.commands.undo()).toBe(false);
    expect(toContent(editor.state.doc)).toBe(content);

    editor.chain().setTextSelection(6).insertContent(' there').run();
    editor.commands.undo();
    expect(toContent(editor.state.doc)).toBe(content);
    editor.commands.redo();
    expect(editor.getText()).toBe('Hello there');
    editor.destroy();
});

test("block colors are written as WordPress's color support writes them, and clearing them restores the block", () => {
    const at = (content: string) => {
        const editor = open(new Editor({ extensions }));
        load(editor, content);
        editor.commands.setTextSelection(2);
        return editor;
    };
    const none = { textSlug: null, text: null, backgroundSlug: null, background: null };
    const heading = '<!-- wp:heading -->\n<h2 class="wp-block-heading">Text</h2>\n<!-- /wp:heading -->';

    // Gutenberg's own output for a palette and a custom text color.
    let editor = at(heading);
    editor.commands.setBlockColors({ ...none, textSlug: 'accent' });
    expect(toContent(editor.state.doc)).toBe(serialized('core__heading__h2-color'));
    editor = at(heading);
    editor.commands.setBlockColors({ ...none, text: '#268ebb' });
    expect(toContent(editor.state.doc)).toBe(serialized('core__heading__deprecated-3'));

    // A paragraph's own class and attributes stay where they were, around a palette text color and a
    // custom background, and clearing both gives back the paragraph exactly.
    const paragraph =
        '<!-- wp:paragraph {"className":"intro","style":{"typography":{"fontStyle":"italic"}}} -->\n' +
        '<p class="intro" style="font-style:italic">Hi</p>\n<!-- /wp:paragraph -->';
    editor = at(paragraph);
    editor.commands.setBlockColors({ ...none, textSlug: 'accent', background: '#fcb900' });
    expect(toContent(editor.state.doc)).toBe(
        '<!-- wp:paragraph {"textColor":"accent","className":"intro","style":{"color":{"background":"#fcb900"},"typography":{"fontStyle":"italic"}}} -->\n' +
            '<p class="intro has-accent-color has-text-color has-background" style="font-style:italic;background-color:#fcb900">Hi</p>\n<!-- /wp:paragraph -->',
    );
    editor.commands.setBlockColors(none);
    expect(toContent(editor.state.doc)).toBe(paragraph);

    // Another palette color takes the old one's place, and the color follows the heading to another level.
    editor = at(serialized('core__heading__deprecated-4'));
    editor.commands.setBlockColors({ ...none, textSlug: 'base' });
    editor.commands.toggleHeading({ level: 3 });
    expect(toContent(editor.state.doc)).toBe(
        '<!-- wp:heading {"level":3,"textColor":"base","style":{"typography":{"textAlign":"center"}}} -->\n' +
            '<h3 class="wp-block-heading has-text-align-center has-base-color has-text-color">Text</h3>\n<!-- /wp:heading -->',
    );
});

test('lists and quotes take block colors on their wrapper, and a list keeps them as it changes type', () => {
    const none = { textSlug: null, text: null, backgroundSlug: null, background: null };
    const item = '<!-- wp:list-item -->\n<li>One</li>\n<!-- /wp:list-item -->';
    const list = `<!-- wp:list -->\n<ul class="wp-block-list">${item}</ul>\n<!-- /wp:list -->`;
    const editor = new Editor({ extensions });
    load(editor, list);
    editor.commands.setTextSelection(3);
    editor.commands.setBlockColors({ ...none, textSlug: 'accent', background: '#fcb900' });
    editor.commands.setListType('orderedList');
    expect(toContent(editor.state.doc)).toBe(
        '<!-- wp:list {"ordered":true,"textColor":"accent","style":{"color":{"background":"#fcb900"}}} -->\n' +
            `<ol class="wp-block-list has-accent-color has-text-color has-background" style="background-color:#fcb900">${item}</ol>\n<!-- /wp:list -->`,
    );
    editor.commands.setListType('bulletList');
    editor.commands.setBlockColors(none);
    expect(toContent(editor.state.doc)).toBe(list);

    const paragraph = '<!-- wp:paragraph -->\n<p>Said</p>\n<!-- /wp:paragraph -->';
    const quote = `<!-- wp:quote -->\n<blockquote class="wp-block-quote">${paragraph}</blockquote>\n<!-- /wp:quote -->`;
    load(editor, quote);
    editor.commands.setTextSelection(3);
    editor.commands.setBlockColors({ ...none, backgroundSlug: 'base' });
    expect(toContent(editor.state.doc)).toBe(
        '<!-- wp:quote {"backgroundColor":"base"} -->\n' +
            `<blockquote class="wp-block-quote has-base-background-color has-background">${paragraph}</blockquote>\n<!-- /wp:quote -->`,
    );
    editor.destroy();
});
