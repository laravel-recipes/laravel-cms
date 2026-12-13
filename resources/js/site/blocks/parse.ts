/**
 * Parses post content in WordPress's block format into the same tree WordPress's
 * `parse_blocks` returns, so content imported from WordPress means the same here.
 *
 * Blocks are HTML comments: `<!-- wp:name {"attrs"} -->…<!-- /wp:name -->`, or
 * `<!-- wp:name /-->` for a block that saved no HTML. A name without a namespace
 * is in `core/`. Text outside any block becomes a block with no name.
 */

export type Attributes = Record<string, unknown>;

export interface Block {
    blockName: string | null;
    attrs: Attributes | null;
    innerBlocks: Block[];
    /** The block's own saved HTML, without its inner blocks. */
    innerHTML: string;
    /** The saved HTML in pieces, with `null` where each inner block goes. */
    innerContent: (string | null)[];
}

/**
 * The exact text each parsed block came from, delimiters included, so an editor
 * can write back blocks it didn't change byte for byte. It's kept beside the
 * tree so the tree stays exactly what `parse_blocks` returns.
 */
export const sources = new WeakMap<Block, string>();

interface Open {
    block: Block;
    tokenStart: number;
    tokenLength: number;
    /** Where the block's HTML not yet copied into it starts. */
    htmlStart: number;
    /** Where text before a top-level block starts, if there is any. */
    leadingTextStart: number | null;
}

// Attributes end at the first `}` followed by whitespace and the comment's end.
const DELIMITER = /<!--\s+(\/)?wp:([a-z][a-z0-9_-]*\/)?([a-z][a-z0-9_-]*)\s+(\{[\s\S]*?\}\s+)?(\/)?-->/g;

function block(blockName: string | null, attrs: Attributes | null, html = ''): Block {
    return { blockName, attrs, innerBlocks: [], innerHTML: html, innerContent: html ? [html] : [] };
}

function text(html: string): Block {
    return { ...block(null, {}, html), innerContent: [html] };
}

function attributes(json: string | undefined): Attributes | null {
    if (json === undefined) {
        return {};
    }
    try {
        const value: unknown = JSON.parse(json.trimEnd());
        return typeof value === 'object' && value !== null ? (value as Attributes) : null;
    } catch {
        return null;
    }
}

function append(target: Block, html: string) {
    if (html) {
        target.innerHTML += html;
        target.innerContent.push(html);
    }
}

export function parse(document: string): Block[] {
    const output: Block[] = [];
    const stack: Open[] = [];
    let offset = 0;

    const addText = (end = document.length) => {
        if (end > offset) {
            const html = document.slice(offset, end);
            const freeform = text(html);
            sources.set(freeform, html);
            output.push(freeform);
        }
    };

    const closeTop = (end?: number, closerEnd = document.length) => {
        const open = stack.pop()!;
        append(open.block, document.slice(open.htmlStart, end));
        sources.set(open.block, document.slice(open.tokenStart, closerEnd));
        if (open.leadingTextStart !== null) {
            const html = document.slice(open.leadingTextStart, open.tokenStart);
            const freeform = text(html);
            sources.set(freeform, html);
            output.push(freeform);
        }
        output.push(open.block);
    };

    const nest = (child: Block, tokenStart: number, tokenEnd: number, after: number) => {
        const parent = stack[stack.length - 1];
        parent.block.innerBlocks.push(child);
        append(parent.block, document.slice(parent.htmlStart, tokenStart));
        parent.block.innerContent.push(null);
        parent.htmlStart = after || tokenEnd;
    };

    DELIMITER.lastIndex = 0;
    for (;;) {
        DELIMITER.lastIndex = offset;
        const found = DELIMITER.exec(document);
        if (!found) {
            if (stack.length === 0) {
                addText();
            }
            while (stack.length > 0) {
                closeTop();
            }
            return output;
        }

        const [token, closer, namespace, name, json, selfClosing] = found;
        const start = found.index;
        const end = start + token.length;
        const blockName = (namespace ?? 'core/') + name;

        if (selfClosing) {
            const empty = block(blockName, attributes(json));
            sources.set(empty, token);
            if (stack.length === 0) {
                addText(start);
                output.push(empty);
                offset = end;
            } else {
                nest(empty, start, end, 0);
                offset = end;
            }
            continue;
        }

        if (!closer) {
            stack.push({
                block: block(blockName, attributes(json)),
                tokenStart: start,
                tokenLength: token.length,
                htmlStart: end,
                leadingTextStart: stack.length === 0 && start > offset ? offset : null,
            });
            offset = end;
            continue;
        }

        // A closer with nothing open: WordPress keeps the rest as text.
        if (stack.length === 0) {
            addText();
            return output;
        }
        if (stack.length === 1) {
            closeTop(start, end);
            offset = end;
            continue;
        }
        const open = stack.pop()!;
        append(open.block, document.slice(open.htmlStart, start));
        sources.set(open.block, document.slice(open.tokenStart, end));
        open.htmlStart = end;
        nest(open.block, open.tokenStart, open.tokenStart + open.tokenLength, end);
        offset = end;
    }
}
