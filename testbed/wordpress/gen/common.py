"""Shared helpers: dates, media, users, comments, and block or classic markup."""
import datetime as dt
import html
import json
import re

from text import FIRST, LAST

YOUTUBE = ["aqz-KE-bpKQ", "YE7VzlLtp-4", "eRsGyueVLvQ", "TLkA0RELQ1g"]  # Blender open movies


def slug(s):
    return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")[:70]


def esc(s):
    return html.escape(s, quote=False)


def spread(r, n, start, end):
    """n sorted datetimes between two dates, during working-ish hours."""
    a, b = dt.datetime.fromisoformat(start), dt.datetime.fromisoformat(end)
    span = int((b - a).total_seconds())
    out = sorted(a + dt.timedelta(seconds=r.randrange(span)) for _ in range(n))
    return [d.replace(hour=r.randint(7, 20), minute=r.choice([0, 5, 12, 15, 30, 42, 45]), second=0) for d in out]


def fmt(d):
    return d.strftime("%Y-%m-%d %H:%M:%S")


def user(r, role, domain, password=None, login=None, bio="", registered="2021-03-01 09:00:00"):
    first, last = r.choice(FIRST), r.choice(LAST)
    login = login or slug(f"{first}{last[0]}").replace("-", "")
    return {"login": login, "email": f"{first.lower()}.{slug(last).replace('-', '')}@{domain}", "first": first,
            "last": last, "role": role, "bio": bio, "password": password, "registered": registered}


def media(r, count, photo_offset, subjects, dates, author="admin", alt_rate=0.75, caption_rate=0.5):
    """Uploads with descriptive filenames; some lack alt text or captions, as real libraries do."""
    out = []
    for i in range(count):
        subj = subjects[i % len(subjects)]
        n = (photo_offset + i) % 160 + 1
        name = slug(subj)
        if i >= len(subjects):
            name += f"-{i // len(subjects) + 1}"
        if r.random() < 0.15:
            name = f"IMG_{r.randint(1000, 9999)}"  # camera-roll names happen
        out.append({"file": f"p{n}.jpg", "filename": name + ".jpg", "title": subj[0].upper() + subj[1:],
                    "alt": subj[0].upper() + subj[1:] if r.random() < alt_rate else "",
                    "caption": (subj[0].upper() + subj[1:] + ".") if r.random() < caption_rate else "",
                    "date": fmt(dates[i % len(dates)]), "author": author})
    return out


# ---- block editor markup -------------------------------------------------

def b_p(t):
    return f"<!-- wp:paragraph -->\n<p>{t}</p>\n<!-- /wp:paragraph -->"


def b_h(t, level=2):
    attrs = "" if level == 2 else f' {{"level":{level}}}'
    return f'<!-- wp:heading{attrs} -->\n<h{level} class="wp-block-heading">{esc(t)}</h{level}>\n<!-- /wp:heading -->'


def b_list(items):
    li = "".join(f"<!-- wp:list-item -->\n<li>{esc(x)}</li>\n<!-- /wp:list-item -->" for x in items)
    return f'<!-- wp:list -->\n<ul class="wp-block-list">{li}</ul>\n<!-- /wp:list -->'


def b_quote(t, cite):
    return (f'<!-- wp:quote -->\n<blockquote class="wp-block-quote"><!-- wp:paragraph -->\n<p>{esc(t)}</p>\n'
            f'<!-- /wp:paragraph --><cite>{esc(cite)}</cite></blockquote>\n<!-- /wp:quote -->')


def b_img(n, caption=""):
    cap = f'<figcaption class="wp-element-caption">{esc(caption)}</figcaption>' if caption else ""
    return (f'<!-- wp:image {{"id":%%IMG_ID:{n}%%,"sizeSlug":"large","linkDestination":"none"}} -->\n'
            f'<figure class="wp-block-image size-large"><img src="%%IMG_URL:{n}%%" alt="%%IMG_ALT:{n}%%" '
            f'class="wp-image-%%IMG_ID:{n}%%"/>{cap}</figure>\n<!-- /wp:image -->')


def b_gallery(ns):
    inner = "\n\n".join(b_img(n) for n in ns)
    return (f'<!-- wp:gallery {{"linkTo":"none"}} -->\n<figure class="wp-block-gallery has-nested-images columns-default '
            f'is-cropped">{inner}</figure>\n<!-- /wp:gallery -->')


def b_embed(vid):
    url = f"https://www.youtube.com/watch?v={vid}"
    return (f'<!-- wp:embed {{"url":"{url}","type":"video","providerNameSlug":"youtube","responsive":true,'
            f'"className":"wp-embed-aspect-16-9 wp-has-aspect-ratio"}} -->\n<figure class="wp-block-embed is-type-video '
            f'is-provider-youtube wp-block-embed-youtube wp-embed-aspect-16-9 wp-has-aspect-ratio"><div '
            f'class="wp-block-embed__wrapper">\n{url}\n</div></figure>\n<!-- /wp:embed -->')


def b_short(code):
    return f"<!-- wp:shortcode -->\n{code}\n<!-- /wp:shortcode -->"


def b_button(text, href):
    return (f'<!-- wp:buttons -->\n<div class="wp-block-buttons"><!-- wp:button -->\n<div class="wp-block-button">'
            f'<a class="wp-block-button__link wp-element-button" href="{href}">{esc(text)}</a></div>\n'
            f'<!-- /wp:button --></div>\n<!-- /wp:buttons -->')


# ---- classic editor markup -----------------------------------------------

def c_img(n, caption=""):
    img = (f'<img class="aligncenter size-large wp-image-%%IMG_ID:{n}%%" src="%%IMG_URL:{n}%%" alt="%%IMG_ALT:{n}%%" '
           f'width="1024" height="683" />')
    if caption:
        return f'[caption id="attachment_%%IMG_ID:{n}%%" align="aligncenter" width="1024"]{img} {esc(caption)}[/caption]'
    return img


def render(blocks, classic=False, media_list=None):
    out = []
    for b in blocks:
        t = b["t"]
        cap = ""
        if t == "img" and b.get("caption") and media_list:
            cap = media_list[b["n"]]["caption"] or media_list[b["n"]]["title"]
        if classic:
            out.append({"p": lambda: f"<p>{b['text']}</p>", "h2": lambda: f"<h2>{esc(b['text'])}</h2>",
                        "list": lambda: "<ul>\n" + "\n".join(f"\t<li>{esc(x)}</li>" for x in b["items"]) + "\n</ul>",
                        "quote": lambda: f"<blockquote>{esc(b['text'])}\n\n— {esc(b['cite'])}</blockquote>",
                        "img": lambda: c_img(b["n"], cap), "embed": lambda: f"https://www.youtube.com/watch?v={b['vid']}",
                        "short": lambda: b["code"],
                        "gallery": lambda: '[gallery ids="' + ",".join(f"%%IMG_ID:{n}%%" for n in b["ns"]) + '"]',
                        "raw": lambda: b["html"]}[t]())
        else:
            out.append({"p": lambda: b_p(b["text"]), "h2": lambda: b_h(b["text"]), "list": lambda: b_list(b["items"]),
                        "quote": lambda: b_quote(b["text"], b["cite"]), "img": lambda: b_img(b["n"], cap),
                        "embed": lambda: b_embed(b["vid"]), "short": lambda: b_short(b["code"]),
                        "gallery": lambda: b_gallery(b["ns"]), "raw": lambda: b["html"],
                        "button": lambda: b_button(b["text"], b["href"])}[t]())
    return "\n\n".join(out)


# ---- comments --------------------------------------------------------------

def comments(tx, after, count, domain_users=(), reply_rate=0.3, statuses=None):
    """count top-level comments after a post date, some with replies. statuses: list of (status, weight)."""
    statuses = statuses or [("1", 1)]
    pool = [s for s, w in statuses for _ in range(w)]
    out = []
    d = after
    for _ in range(count):
        d = d + dt.timedelta(hours=tx.r.randint(2, 90))
        name = tx.person()
        status = tx.pick(pool)
        content = tx.fill(tx.pick(tx.v["comments"]))
        email = f"{slug(name).replace('-', '.')}@example.net"
        if status == "spam":
            name, email = tx.pick(["Best SEO Services", "cheap watches", "Crypto Gains Daily"]), "promo@example.com"
            content = "Great post!! Check my site for amazing deals http://example.com/deals"
        c = {"author": name, "email": email, "content": content, "date": fmt(d), "status": status}
        if status == "1" and tx.r.random() < reply_rate:
            rd = d + dt.timedelta(hours=tx.r.randint(1, 30))
            if domain_users and tx.r.random() < 0.6:
                u = tx.pick(domain_users)
                c["replies"] = [{"author": f"{u['first']} {u['last']}", "email": u["email"], "user": u["login"],
                                 "content": tx.fill(tx.pick(tx.v["replies"])), "date": fmt(rd)}]
            else:
                c["replies"] = [{"author": tx.person(), "email": "reader@example.net",
                                 "content": tx.fill(tx.pick(tx.v["comments"])), "date": fmt(rd)}]
        out.append(c)
    return out


def dump(spec, path):
    with open(path, "w") as f:
        json.dump(spec, f, indent=1)
