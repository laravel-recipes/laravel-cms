/**
 * The Comments block's inner blocks, in the markup WordPress 7.2 gives them, read
 * from the approved comments of the page's entry.
 *
 * Public pages are static, so a few parts render nothing on purpose: avatars (a
 * request to Gravatar), edit links (they're for logged-in editors), and
 * pagination, which needs paged comments. The comment form posts to the CMS
 * without a cookie, so it has no box to remember the commenter. Reply links move
 * the form under their comment with `/comment-reply.js`, as WordPress's
 * comment-reply script does, and point at the comment's anchor, as on sites with Yoast.
 */

import type { Comment, Respond } from '../types';
import { esc, flag, heading, phpDate, string, textAlign, wrapper } from './dynamic';
import { listed } from './query';
import type { BlockContext } from './render';
import { register } from './render';

function commentsOf(context: BlockContext): Comment[] {
    return context.entry?.comments ?? [];
}

/** The number of approved comments on the entry a block shows. */
function countOf(context: BlockContext): number {
    return listed(context.data, context.entry?.id)?.comment_count ?? commentsOf(context).length;
}

register('core/comments-title', ({ attrs, context }) => {
    const count = commentsOf(context).length;
    if (count === 0 || !context.entry) {
        return '';
    }
    const showTitle = flag(attrs.showPostTitle, true);
    const showCount = flag(attrs.showCommentsCount, true);
    const title = `&#8220;${esc(context.entry.title)}&#8221;`;
    const one = count === 1;
    let text: string;
    if (showCount) {
        text = one ? 'One response' : `${count} responses`;
        text += showTitle ? ` to ${title}` : '';
    } else {
        text = one ? 'Response' : 'Responses';
        text += showTitle ? ` to ${title}` : '';
    }
    const tag = heading(attrs, 2);
    return `<${tag} id="comments" ${wrapper(attrs, 'comments-title', [textAlign(attrs)])}>${text}</${tag}>`;
});

/** WordPress's `sanitize_html_class`, for a commenter's login in a class name. */
function htmlClass(value: string): string {
    return value.replace(/%[a-fA-F0-9]{2}/g, '').replace(/[^A-Za-z0-9_-]/g, '');
}

register('core/comment-template', ({ attrs, context, renderInner }) => {
    let comments = commentsOf(context);
    if (comments.length === 0) {
        return '';
    }
    if (context.data.comments_newest_first) {
        comments = [...comments].reverse();
    }
    const ids = new Set(comments.map((c) => c.id));
    const maxDepth = Math.max(1, context.data.comment_depth);
    // Without threading, every comment is listed on its own, by date.
    const childrenOf = (parent: number | null) =>
        maxDepth === 1
            ? parent === null
                ? comments
                : []
            : comments.filter((c) => (c.parent !== null && ids.has(c.parent) ? c.parent : null) === parent);
    // WordPress's comment_class counts every comment, and top-level ones apart, to alternate them.
    let alt = 0;
    let threadAlt = 0;

    const list = (parent: number | null, depth: number): string =>
        childrenOf(parent)
            .map((comment) => {
                const classes = ['comment'];
                if (comment.author_login !== null) {
                    classes.push('byuser', `comment-author-${htmlClass(comment.author_login)}`);
                }
                if (comment.by_post_author) {
                    classes.push('bypostauthor');
                }
                classes.push(alt++ % 2 ? 'odd alt' : 'even');
                if (depth === 1) {
                    classes.push(threadAlt++ % 2 ? 'thread-odd thread-alt' : 'thread-even');
                }
                classes.push(`depth-${depth}`);
                const body = renderInner({ comment });
                const hasChildren = childrenOf(comment.id).length > 0;
                // Past the deepest level, replies follow inside their parent, at its depth.
                const replies = !hasChildren
                    ? ''
                    : depth < maxDepth
                      ? `<ol>${list(comment.id, depth + 1)}</ol>`
                      : list(comment.id, depth);
                return `<li id="comment-${comment.id}" class="${classes.join(' ')}">${body}${replies}</li>`;
            })
            .join('');

    return `<ol ${wrapper(attrs, 'comment-template')}>${list(null, 1)}</ol>`;
});

register('core/comment-author-name', ({ attrs, context }) => {
    const comment = context.comment;
    if (!comment) {
        return '';
    }
    let name = esc(comment.author_name || 'Anonymous');
    if (flag(attrs.isLink, true) && comment.author_url) {
        const target = esc(string(attrs.linkTarget, '_self'));
        name = `<a rel="external nofollow ugc" href="${esc(comment.author_url)}" target="${target}" >${name}</a>`;
    }
    return `<div ${wrapper(attrs, 'comment-author-name', [textAlign(attrs)])}>${name}</div>`;
});

register('core/comment-date', ({ attrs, context }) => {
    const comment = context.comment;
    if (!comment?.datetime) {
        return '';
    }
    const format = string(attrs.format);
    let date = esc(format ? phpDate(format, comment.datetime) : comment.date);
    if (flag(attrs.isLink, true)) {
        date = `<a href="${esc(context.entry?.url ?? '')}#comment-${comment.id}">${date}</a>`;
    }
    return `<div ${wrapper(attrs, 'comment-date')}><time datetime="${esc(comment.datetime)}">${date}</time></div>`;
});

register('core/comment-content', ({ attrs, context }) => {
    const comment = context.comment;
    if (!comment) {
        return '';
    }
    return `<div ${wrapper(attrs, 'comment-content', [textAlign(attrs)])}>${comment.html}</div>`;
});

/**
 * WordPress's comment form, posting to the CMS. `classes` is its wrapper's class
 * attribute. Its hidden `trap` field catches bots, which fill in every field.
 * The script it loads lets reply links move it and set the comment it answers.
 */
export function commentForm(respond: Respond, classes = 'class="comment-respond"'): string {
    const star = respond.required ? ' <span class="required">*</span>' : '';
    const required = respond.required ? ' required' : '';
    const notes = respond.required
        ? ' <span class="required-field-message">Required fields are marked <span class="required">*</span></span>'
        : '';
    return (
        `<div id="respond" ${classes}>` +
        `<h3 id="reply-title" class="comment-reply-title">Leave a Reply <small><a rel="nofollow" id="cancel-comment-reply-link" href="${esc(respond.url)}#respond" style="display:none;">Cancel reply</a></small></h3>` +
        `<form action="${esc(respond.action)}" method="post" id="commentform" class="comment-form">` +
        `<p class="comment-notes"><span id="email-notes">Your email address will not be published.</span>${notes}</p>` +
        '<p class="comment-form-comment"><label for="comment">Comment <span class="required">*</span></label> <textarea id="comment" name="comment" cols="45" rows="8" maxlength="65525" required></textarea></p>' +
        `<p class="comment-form-author"><label for="author">Name${star}</label> <input id="author" name="author" type="text" value="" size="30" maxlength="245" autocomplete="name"${required} /></p>\n` +
        `<p class="comment-form-email"><label for="email">Email${star}</label> <input id="email" name="email" type="email" value="" size="30" maxlength="100" aria-describedby="email-notes" autocomplete="email"${required} /></p>\n` +
        '<p class="comment-form-url"><label for="url">Website</label> <input id="url" name="url" type="url" value="" size="30" maxlength="200" autocomplete="url" /></p>\n' +
        '<p class="comment-form-trap" hidden><label for="trap">Leave this empty</label> <input id="trap" name="trap" type="text" value="" tabindex="-1" autocomplete="off" /></p>\n' +
        '<p class="form-submit wp-block-button"><input name="submit" type="submit" id="submit" class="wp-block-button__link wp-element-button" value="Post Comment" /> ' +
        `<input type="hidden" name="comment_post_ID" value="${respond.entry}" id="comment_post_ID" />\n` +
        '<input type="hidden" name="comment_parent" id="comment_parent" value="0" />\n' +
        '</p></form></div>' +
        '<script src="/comment-reply.js" defer></script>'
    );
}

// The form shows only on an entry that takes comments, as in WordPress.
register('core/post-comments-form', ({ attrs, context }) => {
    const respond = context.entry?.respond;
    return respond
        ? commentForm(respond, wrapper(attrs, 'post-comments-form', ['comment-respond', textAlign(attrs)]))
        : '';
});

/**
 * How deep a comment sits: 1 for a top-level one, counting its parents as
 * WordPress's Comment Reply Link block does.
 */
function depthOf(comment: Comment, comments: Comment[]): number {
    let depth = 1;
    let parent = comment.parent;
    while (parent !== null && depth <= comments.length) {
        depth++;
        parent = comments.find((c) => c.id === parent)?.parent ?? null;
    }
    return depth;
}

/**
 * WordPress's reply link, which `/comment-reply.js` turns into moving the form
 * under the comment. Like WordPress, it shows only while the entry takes comments
 * and the comment isn't already at the deepest level replies may go.
 */
export function replyLink(comment: Comment, comments: Comment[], entryId: number, maxDepth: number): string {
    if (depthOf(comment, comments) >= maxDepth) {
        return '';
    }
    const replyTo = esc(`Reply to ${comment.author_name || 'Anonymous'}`);
    return (
        `<a rel="nofollow" class="comment-reply-link" href="#comment-${comment.id}" data-commentid="${comment.id}" ` +
        `data-postid="${entryId}" data-belowelement="comment-${comment.id}" data-respondelement="respond" ` +
        `data-replyto="${replyTo}" aria-label="${replyTo}">Reply</a>`
    );
}

register('core/comment-reply-link', ({ attrs, context }) => {
    const { comment, entry } = context;
    if (!comment || !entry?.respond) {
        return '';
    }
    const link = replyLink(comment, commentsOf(context), entry.id, context.data.comment_depth);
    return link && `<div ${wrapper(attrs, 'comment-reply-link', [textAlign(attrs)])}>${link}</div>`;
});

// Parts that render nothing on static pages; see the top of this file.
for (const name of [
    'core/comment-author-avatar',
    'core/comment-edit-link',
    'core/comments-pagination',
    'core/comments-pagination-previous',
    'core/comments-pagination-numbers',
    'core/comments-pagination-next',
]) {
    register(name, () => '');
}

register('core/post-comments-count', ({ attrs, context }) => {
    if (!context.entry) {
        return '';
    }
    return `<div ${wrapper(attrs, 'post-comments-count', [textAlign(attrs)])}>${countOf(context)}</div>`;
});

register('core/post-comments-link', ({ attrs, context }) => {
    const entry = context.entry;
    if (!entry) {
        return '';
    }
    const count = countOf(context);
    const text = count === 0 ? 'No comments' : count === 1 ? 'One comment' : `${count} comments`;
    // WordPress leaves this one href unquoted.
    const href = `${esc(entry.url)}#${count === 0 ? 'respond' : 'comments'}`;
    const link = `<a href=${href}>${text}<span class="screen-reader-text"> on ${esc(entry.title)}</span></a>`;
    return `<div ${wrapper(attrs, 'post-comments-link', [textAlign(attrs)])}>${link}</div>`;
});
