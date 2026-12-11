"""The Meridian Review: mid-size publisher. 1,500 posts over six years, dated permalinks, Yoast, Redirection, Co-Authors Plus."""
from common import *
from text import Text

SECTIONS = {"news": ["local", "state", "national"], "culture": ["film", "music", "books", "food"],
            "science": ["climate", "health"], "opinion": ["columns", "letters"], "business": [], "sport": []}

V = {
    "town": ["Ashford", "the county seat", "Millbrook", "the Eastside", "Port Calloway", "Riverbend", "Granger Heights"],
    "body": ["the city council", "the school board", "the state legislature", "the planning commission",
             "the hospital board", "the transit authority", "the water district"],
    "topic": ["housing costs", "the new library", "bus routes", "the river cleanup", "teacher pay", "a stadium deal",
              "broadband access", "the downtown plan", "wildfire smoke", "a heat wave", "property taxes",
              "the farmers market", "a factory closure", "the bridge repairs", "rent control", "the zoning rewrite"],
    "work": ["a debut novel about two sisters", "a four-hour documentary", "a sprawling family saga", "a quiet jazz record",
             "a slow-burn thriller", "a cookbook built on grandmothers' recipes", "a memoir of the night shift",
             "a concept album about rivers", "an animated film for adults", "a play set in a laundromat"],
    "title_news": ["{body} votes on {topic}", "What {topic} means for {town}", "{town} residents push back on {topic}",
                   "Inside the fight over {topic}", "{body} delays decision on {topic}", "{n} questions about {topic}, answered",
                   "{town} braces for {topic}", "A timeline of {topic} in {town}", "Why {topic} keeps coming back",
                   "{body} member resigns amid {topic} dispute", "Explainer: {topic} and your wallet",
                   "{town} gets {money} for {topic}", "How {topic} divided {town}"],
    "title_culture": ["Review: {work}", "{person} on {work}", "The best {art} of {month}", "{work}, reconsidered",
                      "Ten minutes with {person}", "What to watch this weekend", "Our critics on {work}",
                      "{person}'s new book is {adj}", "Why {work} is the year's sleeper hit"],
    "title_science": ["New study links {topic} to health outcomes", "What scientists know about {topic}",
                      "{town}'s air quality during {topic}", "The data behind {topic}", "A researcher's year studying {topic}"],
    "title_opinion": ["We need to talk about {topic}", "Letter: {town} deserves better on {topic}",
                      "{body} is getting {topic} wrong", "In defense of {topic}", "The quiet cost of {topic}"],
    "title_business": ["{town} firm hires {n} after {topic}", "Small businesses weigh {topic}", "The economics of {topic}"],
    "title_sport": ["{town} high school wins in overtime", "Season preview: {town} Hawks", "Coach {person} on rebuilding"],
    "art": ["films", "records", "books", "shows", "podcasts"],
    "adj": ["a triumph", "uneven but brave", "essential", "a quiet marvel", "frustrating", "funnier than expected"],
    "para": ["{body} met on {day} night for more than four hours, and {topic} dominated the public comment period.",
             "{person}, who has lived in {town} for {n} years, said the change would hit renters hardest.",
             "A spokesperson for {body} did not respond to a request for comment by publication time.",
             "Records obtained by the Review show the cost has risen {pct} percent since the plan was first proposed.",
             "Supporters argue that {topic} is overdue; critics say the process has been rushed.",
             "The vote is expected in {month}, though similar decisions have slipped before.",
             "{work} arrives with a lot of expectation, and most of it is earned.",
             "There are moments, especially in the second half, where the pacing sags.",
             "{person} has a gift for small details: a kettle left on, a name half-remembered.",
             "Researchers surveyed {big} households across the region over three years.",
             "The findings are preliminary and have not yet been peer reviewed.",
             "\u201cWe're not against growth,\u201d said {person}. \u201cWe're against being left out of the room.\u201d",
             "This is the {n}th time the issue has come before {body} since 2019.",
             "Readers can find the full documents linked at the bottom of this story.",
             "In {town}, the effects are already visible on Main Street.",
             "The budget sets aside {money} for the first phase, with more promised later.",
             "It is, in the end, a story about who gets to decide what a place becomes.",
             "Correction: an earlier version of this story misstated the date of the hearing."],
    "subheads": ["What happens next", "The background", "By the numbers", "What residents said", "The verdict"],
    "quotes": ["This is the most important decision the council will make this decade.",
               "We have been asking for this for twenty years.", "Nobody reads the fine print until it's too late."],
    "list_items": ["Public hearing: {month} {n}", "Comment deadline: {day}", "Estimated cost: {money}",
                   "Affected households: {big}", "Next vote: {month}", "Contact your representative"],
    "comments": ["Thanks for covering this. Nobody else is.", "This article leaves out the history of {topic} in {town}.",
                 "I was at that meeting and it was even more chaotic than described.", "Great review, I'll check out {work}.",
                 "Strongly disagree. {body} has handled {topic} well.", "Typo in the third paragraph, FYI.",
                 "Where can I find the documents mentioned?", "Subscribed because of reporting like this.",
                 "How does this compare with what happened in {town}?", "{first} here, lived in {town} {n} years. Spot on."],
    "replies": ["Thanks, we've fixed it.", "The documents are linked at the bottom of the story.",
                "We'll be following up on {topic} next week.", "Appreciate you reading, {first}."],
}


def build():
    tx = Text(4, V)
    r = tx.r
    dom = "meridianreview.example.org"
    roles = ["administrator", "administrator", "editor", "editor", "editor", "author", "author", "author", "author",
             "contributor", "contributor", "subscriber"]
    users = []
    for i, role in enumerate(roles):
        u = user(r, role, dom, password=("modern" if i % 3 == 0 else "phpass" if i % 3 == 1 else None),
                 bio=f"{role.title()} at the Review." if role != "subscriber" else "",
                 registered=fmt(spread(r, 1, "2019-01-01", "2024-06-01")[0]))
        if any(x["login"] == u["login"] for x in users):
            u["login"] += str(i)
        users.append(u)
    users[0]["login"], users[0]["first"], users[0]["last"] = "eic", "Helen", "Marsh"
    users[0]["email"] = f"helen.marsh@{dom}"
    users[2]["extra_roles"] = ["author"]  # someone with two roles
    writers = [u["login"] for u in users if u["role"] in ("editor", "author")]
    guests = []
    for i in range(6):
        first, last = r.choice(["Ines", "Marcus", "Femi", "Ruth", "Kenji", "Lara"]), r.choice(["Oduya", "Strand", "Bellamy", "Cho", "Varga", "Hale"])
        guests.append({"login": f"cap-{slug(first + '-' + last)}", "name": f"{first} {last}", "first": first, "last": last,
                       "email": f"{slug(first)}@freelance.example.net", "bio": "Freelance contributor."})
    terms = []
    for parent, kids in SECTIONS.items():
        terms.append({"tax": "category", "slug": parent, "name": parent.title(),
                      "description": f"{parent.title()} coverage from the Meridian Review."})
        terms += [{"tax": "category", "slug": k, "name": k.title(), "parent": parent} for k in kids]
    tags = [slug(t) for t in V["topic"]] + ["elections", "investigation", "explainer", "photo-essay", "podcast", "data"]
    terms += [{"tax": "post_tag", "slug": t, "name": t.replace("-", " ")} for t in tags]
    dates = spread(r, 1500, "2020-12-01", "2026-12-08")
    subjects = ["council chamber", "main street storefronts", "river at dusk", "protest signs", "school hallway",
                "concert crowd", "bookshop shelves", "laboratory bench", "construction crane", "farmers market",
                "bridge under repair", "stadium lights", "city hall steps", "bus stop", "film festival marquee",
                "smoke over the hills", "newsroom desk", "voting booth", "library reading room", "harbor cranes"]
    med = media(r, 90, 20, subjects, dates[::17], author=users[2]["login"], alt_rate=0.55, caption_rate=0.7)
    kinds = {"news": "news", "local": "news", "state": "news", "national": "news", "culture": "culture", "film": "culture",
             "music": "culture", "books": "culture", "food": "culture", "science": "science", "climate": "science",
             "health": "science", "opinion": "opinion", "columns": "opinion", "letters": "opinion", "business": "business",
             "sport": "sport"}
    cat_weights = (["local"] * 6 + ["state"] * 3 + ["national"] * 2 + ["film", "music", "books", "food"] * 2 +
                   ["climate", "health", "columns", "columns", "letters", "business", "business", "sport", "sport"])
    statuses = ["publish"] * 1500
    for i in range(1475, 1490):
        statuses[i] = "draft"
    for i in (1490, 1491, 1492, 1493):
        statuses[i] = "pending"
    for i in (1494, 1495, 1496, 1497, 1498, 1499):
        statuses[i] = "future"
    for i in (300, 800, 1200):
        statuses[i] = "private"
    for i in (150, 650):
        statuses[i] = "trash"
    posts = []
    comment_budget = 3000
    for i, d in enumerate(dates):
        st = statuses[i]
        if st == "future":
            d = dt.datetime(2026, 12, 15 + (i - 1494), 6, 0)
        cat = r.choice(cat_weights)
        kind = kinds[cat]
        title = tx.title(kind)
        classic = d.year < 2022  # the site switched editors in early 2022
        blocks = tx.body("post", paras=(4, 9), photos=len(med))
        if kind == "culture" and r.random() < 0.15:
            blocks.insert(1, {"t": "embed", "vid": r.choice(YOUTUBE)})
        if r.random() < 0.04:
            blocks.insert(2, {"t": "gallery", "ns": r.sample(range(len(med)), r.randint(3, 6))})
        if r.random() < 0.05 and posts:
            ref = r.choice(posts)["key"]
            blocks.append({"t": "p", "text": f'Related: <a href="%%LINK:{ref}%%">our earlier coverage</a>.'})
        cats = [cat]
        primary = cat
        if r.random() < 0.25:
            cats.append(r.choice([c for c in kinds if c != cat]))
        p = {"key": f"p{i}", "type": "post", "title": title, "date": fmt(d), "status": st,
             "author": r.choice(writers), "content": render(blocks, classic=classic, media_list=med),
             "terms": {"category": cats, "post_tag": r.sample(tags, r.choice([0, 1, 2, 2, 3, 4]))},
             "seo": {"plugin": "yoast", "primary_cat": primary}}
        if r.random() < 0.8:
            p["featured"] = r.randrange(len(med))
        if r.random() < 0.6:
            p["seo"]["desc"] = tx.para("post", (1, 1))[:155]
            p["seo"]["focus"] = title.lower().split(":")[-1].strip()[:40]
        if r.random() < 0.15:
            p["seo"]["title"] = f"{title} | %%sitename%%"
        if r.random() < 0.01:
            p["seo"]["noindex"] = True
        if r.random() < 0.03:
            p["seo"]["canonical"] = f"https://wire.example.com/story/{r.randint(10000, 99999)}"
        if r.random() < 0.06:
            p["old_slugs"] = [slug(title) + "-draft", "untitled-" + str(r.randint(10, 99))][: r.randint(1, 2)]
        if r.random() < 0.05:
            p["coauthors"] = [p["author"], r.choice(guests)["login"]]
        elif r.random() < 0.04:
            p["coauthors"] = [r.choice(guests)["login"]]
        if kind == "opinion" and r.random() < 0.3:
            p["format"] = "aside"
        if i % 75 == 10:
            p["revisions"] = [render(blocks[:2], classic=classic), render(blocks[:-1], classic=classic)]
        if r.random() < 0.08:
            p["excerpt"] = tx.para("post", (1, 1))
        if i in (1460, 1470):
            p["sticky"] = True
        if st == "publish" and comment_budget > 0:
            n = min(comment_budget, r.choice([0, 0, 0, 1, 1, 2, 2, 3, 4, 6, 9]))
            comment_budget -= n
            p["comments"] = comments(tx, d, n, [users[0], users[2]], reply_rate=0.2,
                                     statuses=[("1", 14), ("0", 2), ("spam", 2), ("trash", 1)])
        posts.append(p)
    pg = lambda key, title, paras, d="2020-11-20 10:00:00": {
        "key": key, "type": "page", "title": title, "slug": slug(title), "date": d,
        "content": render([{"t": "p", "text": tx.para("post")} for _ in range(paras)]),
        "seo": {"plugin": "yoast", "desc": tx.para("post", (1, 1))[:150]}}
    pages = [pg("about", "About the Review", 4), pg("staff", "Staff", 2), pg("ethics", "Ethics Policy", 6),
             pg("corrections", "Corrections", 2), pg("tips", "Send Us a Tip", 2), pg("advertise", "Advertise", 2),
             pg("newsletters", "Newsletters", 2), pg("privacy", "Privacy Policy", 5), pg("terms", "Terms of Use", 5),
             pg("subscribe", "Subscribe", 3)]
    pages[1]["parent"] = "about"
    pages[2]["parent"] = "about"
    # 200 redirect rules: the legacy CMS's URLs, renamed sections, campaign links, conditions and regex
    redirects = [{"from": r"^/archives/(\d+)$", "to": "/?p=$1", "regex": True, "title": "Old CMS numeric URLs"},
                 {"from": r"^/section/([a-z-]+)/?$", "to": "/category/$1/", "regex": True},
                 {"from": r"^/story/(\d{4})/(\d{2})/([a-z0-9-]+)\.html$", "to": "/$1/$2/$3/", "regex": True},
                 {"from": r"^/feeds?/(rss|atom)\.xml$", "to": "/feed/", "regex": True},
                 {"from": r"^/author/([a-z]+)\.html$", "to": "/author/$1/", "regex": True},
                 {"from": "/category/arts/", "to": "/category/culture/"},
                 {"from": "/category/arts/movies/", "to": "/category/culture/film/"},
                 {"from": "/category/environment/", "to": "/category/science/climate/"},
                 {"from": "/staff-directory/", "to": "/about-the-review/staff/"},
                 {"from": "/contact-us/", "to": "/send-us-a-tip/"},
                 {"from": "/members-only/", "match": "login", "action_data": {"logged_in": "/subscribe/", "logged_out": "/wp-login.php"}},
                 {"from": "/app/", "match": "agent", "action_data": {"agent": "iPhone|Android", "regex": True,
                                                                     "url_from": "https://apps.example.com/meridian", "url_notfrom": "/newsletters/"}},
                 {"from": "/partner/", "match": "referrer", "action_data": {"referrer": "partner.example.com", "regex": False,
                                                                           "url_from": "/subscribe/", "url_notfrom": "/"}},
                 {"from": "/2019-election-guide/", "action": "error", "code": 410, "action_data": {}},
                 {"from": "/print-edition/", "action": "error", "code": 410, "action_data": {}},
                 {"from": "/podcast/", "to": "https://podcasts.example.com/meridian", "code": 302}]
    pubs = [p for p in posts if p["status"] == "publish"]
    for p in r.sample(pubs, 120):
        y, m = p["date"][:4], p["date"][5:7]
        redirects.append({"from": f"/{slug(p['title'])[:30]}.html", "to": f"/{y}/{m}/{slug(p['title'])}/"})
    for k in range(64):
        redirects.append({"from": f"/go/{slug(tx.fill('{topic}'))}-{k}", "to": f"/?utm_campaign=newsletter-{k}", "code": 302})
    menus_nav = [{"title": s.title(), "url": f"/category/{s}/"} for s in SECTIONS] + [{"title": "Subscribe", "post": "subscribe"}]
    return {
        "site": {"permalink": "/%year%/%monthnum%/%postname%/", "category_base": "",
                 "options": {"blogdescription": "Independent news and culture since 2008", "posts_per_page": 15,
                             "timezone_string": "America/Los_Angeles", "default_comment_status": "open",
                             "comment_moderation": 0, "comments_notify": 0, "thread_comments_depth": 3},
                 "options_merge": {"wpseo_titles": {"company_name": "The Meridian Review", "company_or_person": "company",
                                                    "separator": "sc-pipe", "stripcategorybase": False}}},
        "users": users, "guest_authors": guests, "terms": terms, "media": med, "posts": pages + posts,
        "redirects": redirects[:200], "navigation": [{"name": "Sections", "items": menus_nav}],
    }
