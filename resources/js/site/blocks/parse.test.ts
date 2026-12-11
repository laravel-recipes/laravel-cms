import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, test } from 'vitest';
import { parse } from './parse';

// `npm run fixtures` downloads them. Gutenberg trims each file before parsing it.
const fixtures = join(process.cwd(), 'storage/fixtures/gutenberg/blocks');
const names = readdirSync(fixtures)
    .filter((file) => file.endsWith('.parsed.json'))
    .map((file) => file.replace('.parsed.json', ''));

describe("parses every Gutenberg fixture into WordPress's tree", () => {
    test.each(names)('%s', (name) => {
        const html = readFileSync(join(fixtures, `${name}.html`), 'utf8').trim();
        const expected: unknown = JSON.parse(readFileSync(join(fixtures, `${name}.parsed.json`), 'utf8'));
        expect(parse(html)).toEqual(expected);
    });
});

test('keeps text around blocks, and the rest of the document after a stray closer', () => {
    expect(parse('a<!-- wp:x /-->b<!-- /wp:y -->c')).toEqual([
        { blockName: null, attrs: {}, innerBlocks: [], innerHTML: 'a', innerContent: ['a'] },
        { blockName: 'core/x', attrs: {}, innerBlocks: [], innerHTML: '', innerContent: [] },
        {
            blockName: null,
            attrs: {},
            innerBlocks: [],
            innerHTML: 'b<!-- /wp:y -->c',
            innerContent: ['b<!-- /wp:y -->c'],
        },
    ]);
});
