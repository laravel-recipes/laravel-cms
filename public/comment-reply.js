/**
 * Reply links for the comment form: a link moves the form under the comment it
 * answers and sets the form's parent, and "Cancel reply" puts it back. Reply
 * links and the form use WordPress's markup and IDs, so this works with the
 * Comments blocks and the starter layouts alike. Without it, the form still
 * posts top-level comments.
 */
(function () {
    var respond = document.getElementById('respond');
    var parent = document.getElementById('comment_parent');
    var title = document.getElementById('reply-title');
    var cancel = document.getElementById('cancel-comment-reply-link');
    if (!respond || !parent) {
        return;
    }
    var heading = title && title.firstChild && title.firstChild.nodeType === 3 ? title.firstChild : null;
    var original = heading ? heading.textContent : '';
    var home = document.createElement('div');
    home.id = 'wp-temp-form-div';
    home.hidden = true;

    function moveUnder(link) {
        var below = document.getElementById(link.getAttribute('data-belowelement'));
        if (!below) {
            return false;
        }
        if (!home.parentNode) {
            respond.parentNode.insertBefore(home, respond);
        }
        below.parentNode.insertBefore(respond, below.nextSibling);
        parent.value = link.getAttribute('data-commentid');
        if (heading) {
            heading.textContent = link.getAttribute('data-replyto') + ' ';
        }
        if (cancel) {
            cancel.style.display = '';
        }
        var comment = document.getElementById('comment');
        if (comment) {
            comment.focus();
        }
        return true;
    }

    function putBack() {
        if (home.parentNode) {
            home.parentNode.insertBefore(respond, home);
            home.parentNode.removeChild(home);
        }
        parent.value = '0';
        if (heading) {
            heading.textContent = original;
        }
        if (cancel) {
            cancel.style.display = 'none';
        }
    }

    document.addEventListener('click', function (event) {
        var target = event.target instanceof Element ? event.target : null;
        var link = target && target.closest('.comment-reply-link');
        if (link && moveUnder(link)) {
            event.preventDefault();
        } else if (target && target.closest('#cancel-comment-reply-link')) {
            event.preventDefault();
            putBack();
        }
    });
})();
