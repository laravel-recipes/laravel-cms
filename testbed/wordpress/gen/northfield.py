"""Northfield Arts Trust: small arts non-profit built with Elementor, The Events Calendar, WPForms Lite, Rank Math."""
import itertools
from common import *
from text import Text

V = {
    "art": ["printmaking", "ceramics", "watercolour", "community choir", "youth theatre", "photography",
            "life drawing", "textile art", "poetry", "jazz"],
    "space": ["the Mill Gallery", "Studio 3", "the Riverside Hall", "the Old Library", "the Courtyard"],
    "title_post": ["Open call: {art} artists for our {month} show", "Behind the scenes at {space}",
                   "Artist interview: {person}", "{art} workshops are back", "Our {month} programme is out",
                   "What the Arts Council grant means for {space}", "A year of {art} in Northfield"],
    "title_event": ["{art} for beginners", "Open studio: {art}", "Late opening at {space}", "{art} masterclass with {person}",
                    "Family {art} morning", "Artist talk: {person}", "Exhibition opening: {art} now",
                    "Community {art} showcase", "Members' evening at {space}"],
    "para": ["Northfield Arts Trust has run {space} since 1994, and every season brings a new mix of work.",
             "This term's {art} sessions are led by {person}, whose work has shown across the region.",
             "All materials are provided, and no previous experience is needed.",
             "Tickets are pay-what-you-can, with a suggested donation of {money}.",
             "{space} is step-free and has a hearing loop; ask a volunteer if you need anything.",
             "We had {big} visitors last year, more than {pct} percent of them from Northfield itself.",
             "The open call closes at the end of {month}, and we read every submission.",
             "Our members get early booking and a ten percent discount in the shop.",
             "{person} started as a volunteer and now curates two shows a year.",
             "Workshops run on {day} evenings from 6:30 to 8:30."],
    "subheads": ["What to bring", "About the artist", "Accessibility", "Booking"],
    "comments": ["Can't wait for this!", "Is there parking at {space}?"],
    "replies": ["Yes, behind the building on {day}s."],
}


class El:
    """Builds Elementor container/widget trees with random 7-char ids."""
    def __init__(self, r):
        self.r = r

    def id(self):
        return "".join(self.r.choice("0123456789abcdef") for _ in range(7))

    def box(self, *els, direction="column", settings=None):
        s = {"flex_direction": direction, "content_width": "boxed"}
        s.update(settings or {})
        return {"id": self.id(), "elType": "container", "isInner": False, "settings": s, "elements": list(els)}

    def w(self, kind, **settings):
        return {"id": self.id(), "elType": "widget", "widgetType": kind, "isInner": False, "settings": settings, "elements": []}

    def heading(self, t, tag="h2"):
        return self.w("heading", title=t, header_size=tag)

    def text(self, html_):
        return self.w("text-editor", editor=html_)

    def image(self, n):
        return self.w("image", image={"id": f"%%IMG_ID:{n}%%", "url": f"%%IMG_URL_FULL:{n}%%", "alt": "", "source": "library"},
                      image_size="large")

    def button(self, t, link):
        return self.w("button", text=t, link={"url": link, "is_external": "", "nofollow": ""}, align="center")

    def short(self, code):
        return self.w("shortcode", shortcode=code)


def fallback(tree):
    """The HTML Elementor saves to post_content so the page still reads without it."""
    out = []
    for n in tree:
        if n["elType"] == "widget":
            s = n["settings"]
            k = n["widgetType"]
            if k == "heading":
                out.append(f"<{s['header_size']}>{esc(s['title'])}</{s['header_size']}>")
            elif k == "text-editor":
                out.append(s["editor"])
            elif k == "image":
                out.append(f'<img src="{s["image"]["url"]}" alt="" />')
            elif k == "button":
                out.append(f'<a href="{s["link"]["url"]}">{esc(s["text"])}</a>')
            elif k == "shortcode":
                out.append(s["shortcode"])
            elif k == "icon-list":
                out.append("<ul>" + "".join(f"<li>{esc(i['text'])}</li>" for i in s["icon_list"]) + "</ul>")
        else:
            out.append(fallback(n["elements"]))
    return "\n".join(out)


def build():
    tx = Text(3, V)
    r = tx.r
    el = El(r)
    dom = "northfield-arts.example.org"
    users = [
        {"login": "ruth.adeyemi", "email": f"ruth@{dom}", "first": "Ruth", "last": "Adeyemi", "role": "administrator",
         "bio": "Director.", "password": "modern", "registered": "2018-01-08 09:00:00"},
        {"login": "pcallahan", "email": f"pat@{dom}", "first": "Pat", "last": "Callahan", "role": "editor",
         "bio": "Programme and marketing.", "password": "phpass", "registered": "2020-04-14 11:00:00"},
        {"login": "webagency", "email": "support@pixelbarn.example.com", "first": "Pixel", "last": "Barn",
         "role": "administrator", "bio": "The agency that built the site.", "registered": "2018-01-02 09:00:00"},
    ]
    dates = spread(r, 24, "2022-06-01", "2026-11-20")
    subjects = ["gallery opening crowd", "ceramics wheel", "printmaking press", "choir rehearsal", "youth theatre stage",
                "watercolour palette", "artist at work", "mill gallery exterior", "textile loom", "poetry reading",
                "jazz trio", "children painting"]
    med = media(r, 30, 80, subjects, dates, author="pcallahan", alt_rate=0.4, caption_rate=0.2)
    forms = [
        {"key": "contact", "plugin": "wpforms", "title": "Contact Us", "submit": "Send message",
         "fields": [{"type": "name", "label": "Name", "format": "first-last", "required": True},
                    {"type": "email", "label": "Email", "required": True},
                    {"type": "select", "label": "What is this about?", "choices_list": ["Workshops", "Hiring a space", "Volunteering", "Something else"]},
                    {"type": "textarea", "label": "Message", "required": True}]},
        {"key": "hire", "plugin": "wpforms", "title": "Space Hire Enquiry", "submit": "Send enquiry",
         "thanks": "Thanks, our bookings team replies within two working days.",
         "fields": [{"type": "name", "label": "Your name", "format": "simple", "required": True},
                    {"type": "email", "label": "Email", "required": True},
                    {"type": "text", "label": "Phone"},
                    {"type": "radio", "label": "Which space?", "choices_list": ["The Mill Gallery", "Studio 3", "Riverside Hall"]},
                    {"type": "text", "label": "Preferred date", "placeholder": "e.g. 14 March"},
                    {"type": "number", "label": "Expected guests"},
                    {"type": "textarea", "label": "Tell us about your event"}]},
        {"key": "news", "plugin": "mc4wp", "title": "Newsletter",
         "markup": '<p><label>Email address: <input type="email" name="EMAIL" placeholder="Your email address" required /></label></p>\n<p><input type="submit" value="Sign up" /></p>'},
    ]
    seo = lambda t: {"plugin": "rankmath", "title": f"{t} %sep% %sitename%", "desc": tx.para("post", (1, 1))[:155],
                     "focus": t.lower().split(":")[0][:30]}

    def epage(key, title, sections, d="2022-05-01 10:00:00", parent=None):
        tree = sections
        p = {"key": key, "type": "page", "title": title, "slug": slug(title), "date": d, "elementor": tree,
             "content": fallback(tree), "template": "elementor_header_footer", "seo": seo(title)}
        if parent:
            p["parent"] = parent
        return p

    hero = lambda t, sub, n: el.box(el.heading(t, "h1"), el.text(f"<p>{sub}</p>"), el.button("See what's on", "%%LINK:whats-on%%"),
                                     settings={"background_background": "classic",
                                               "background_image": {"id": f"%%IMG_ID:{n}%%", "url": f"%%IMG_URL_FULL:{n}%%"},
                                               "min_height": {"unit": "vh", "size": 70}})
    cols = lambda *items: el.box(*[el.box(el.image(n), el.heading(h, "h3"), el.text(f"<p>{tx.para('post', (1, 2))}</p>"))
                                   for n, h in items], direction="row")
    pages = [
        epage("home", "Home", [hero("Art for everyone in Northfield", "Exhibitions, workshops and performances at the Mill since 1994.", 0),
                               cols((1, "Exhibitions"), (2, "Workshops"), (3, "Performances")),
                               el.box(el.heading("Stay in touch"), el.short('[mc4wp_form id="%%FORM:news%%"]')),
                               el.box(el.heading("Upcoming"), el.short("[tribe_events_list limit=\"3\"]"))]),
        epage("about", "About", [hero("About the Trust", "A small team, a big old mill, and hundreds of volunteers.", 4),
                                 el.box(el.text("".join(f"<p>{tx.para('post')}</p>" for _ in range(3)))),
                                 el.box(el.w("icon-list", icon_list=[{"text": f"{y}: {tx.fill('{art}')} programme launched", "_id": el.id()}
                                                                    for y in (1994, 2003, 2011, 2019, 2024)]))]),
        epage("team", "Our Team", [el.box(el.heading("Our team", "h1")),
                                   el.box(*[el.box(el.image(5 + k), el.heading(tx.person(), "h3"),
                                                   el.text(f"<p>{r.choice(['Director', 'Programme lead', 'Bookings', 'Learning officer', 'Technician', 'Shop manager'])}</p>"))
                                            for k in range(6)], direction="row", settings={"flex_wrap": "wrap"})], parent="about"),
        epage("whats-on", "What's On", [el.box(el.heading("What's on", "h1"), el.text("<p>Workshops, talks and openings this season.</p>"),
                                               el.short("[tribe_events view=\"list\"]"))]),
        epage("workshops", "Workshops", [hero("Workshops", "Small groups, all materials included.", 2), cols((7, "Ceramics"), (8, "Printmaking"), (9, "Life drawing"))]),
        epage("hire", "Hire a Space", [hero("Hire a space", "Three rooms for rehearsals, parties and meetings.", 10),
                                       el.box(el.heading("Enquire"), el.short('[wpforms id="%%FORM:hire%%" title="false"]'))]),
        epage("support", "Support Us", [hero("Support the Trust", "Membership starts at $5 a month.", 11),
                                        cols((12, "Become a member"), (13, "Leave a legacy"), (14, "Volunteer"))]),
        epage("membership", "Membership", [el.box(el.heading("Membership", "h1"), el.text(f"<p>{tx.para('post')}</p>"),
                                                  el.button("Join now", "https://example.com/join"))], parent="support"),
        epage("open-call", "Open Call 2027", [el.box(el.heading("Open call 2027", "h1"), el.text(f"<p>{tx.para('post')}</p><p>{tx.para('post')}</p>"))],
              d="2026-10-01 09:00:00"),
        epage("contact", "Contact", [el.box(el.heading("Get in touch", "h1"), el.text("<p>The Mill, 12 Weir Road, Northfield</p>"),
                                            el.short('[wpforms id="%%FORM:contact%%"]'))]),
        {"key": "news", "type": "page", "title": "News", "slug": "news", "date": "2022-05-01 10:00:00", "content": ""},
        {"key": "privacy", "type": "page", "title": "Privacy Policy", "slug": "privacy-policy", "date": "2022-05-01 10:00:00",
         "content": render([{"t": "p", "text": tx.para("post")} for _ in range(4)])},
        {"key": "access", "type": "page", "title": "Accessibility", "slug": "accessibility", "date": "2023-03-01 10:00:00",
         "content": render([{"t": "p", "text": tx.para("post")} for _ in range(2)])},
        epage("landing-xmas", "Winter Fair", [hero("Winter Fair", "Makers' market, mulled apple juice and carols in the courtyard.", 15)],
              d="2025-11-01 10:00:00"),
        epage("landing-summer", "Summer School", [hero("Summer School", "Five days of making for ages 8 to 14.", 16),
                                                  cols((17, "Monday: clay"), (18, "Wednesday: print"), (19, "Friday: show"))],
              d="2026-04-01 10:00:00"),
    ]
    posts = []
    for i, d in enumerate(dates):
        t = tx.title("post")
        p = {"key": f"post{i}", "type": "post", "title": t, "date": fmt(d), "author": r.choice(["pcallahan", "ruth.adeyemi"]),
             "content": render(tx.body("post", paras=(2, 4), photos=len(med)), media_list=med),
             "terms": {"category": [r.choice(["news", "artists", "open-calls"])]}, "featured": r.randrange(len(med)),
             "seo": seo(t)}
        if i % 6 == 2:  # an editor built a few posts in Elementor too
            tree = [el.box(el.image(p["featured"]), el.text("".join(f"<p>{tx.para('post')}</p>" for _ in range(3))))]
            p["elementor"], p["content"] = tree, fallback(tree)
        posts.append(p)
    terms = [{"tax": "category", "slug": s, "name": s.replace("-", " ").title()} for s in ["news", "artists", "open-calls"]]
    terms += [{"tax": "tribe_events_cat", "slug": s, "name": s.title()} for s in ["workshop", "exhibition", "talk", "family", "performance"]]
    venues = [{"key": "mill", "name": "The Mill Gallery", "address": "12 Weir Road", "city": "Northfield", "state": "MN", "zip": "55057"},
              {"key": "hall", "name": "Riverside Hall", "address": "40 Water Street", "city": "Northfield", "state": "MN", "zip": "55057"},
              {"key": "library", "name": "Northfield Public Library", "address": "210 Washington St", "city": "Northfield", "state": "MN", "zip": "55057"}]
    events = []
    edates = spread(r, 40, "2025-09-01", "2027-06-30")
    for i, d in enumerate(edates):
        t = tx.title("event")
        start = d.replace(hour=r.choice([10, 14, 18, 19]), minute=r.choice([0, 30]))
        events.append({"key": f"event{i}", "title": t, "start": fmt(start), "end": fmt(start + dt.timedelta(hours=r.choice([1, 2, 3]))),
                       "content": render([{"t": "p", "text": tx.para("post")}, {"t": "p", "text": tx.para("post")}]),
                       "venue": r.choice(["mill", "mill", "hall", "library"]), "cost": r.choice(["", "Free", "10", "25", "5 to 15"]),
                       "cats": [r.choice(["workshop", "exhibition", "talk", "family", "performance"])],
                       "featured": r.randrange(len(med)), "author": "pcallahan",
                       **({"seo": seo(t)} if r.random() < 0.5 else {})})
    redirects = [{"from": "/whats-on-2024/", "to": "/whats-on/"}, {"from": "/donate/", "to": "/support-us/"},
                 {"from": "/members/", "to": "/support-us/membership/"}, {"from": "/summer/", "to": "/summer-school/", "code": 302},
                 {"from": "/index.php/contact-us/", "to": "/contact/"}, {"from": "/gallery/", "to": "/whats-on/"}]
    menu = [{"title": "What's On", "post": "whats-on"}, {"title": "Workshops", "post": "workshops"},
            {"title": "Hire", "post": "hire"},
            {"title": "Support", "post": "support", "children": [{"title": "Membership", "post": "membership"}]},
            {"title": "About", "post": "about", "children": [{"title": "Team", "post": "team"}, {"title": "News", "post": "news"}]},
            {"title": "Contact", "post": "contact"}]
    return {
        "site": {"permalink": "/%postname%/", "front": "home", "blog": "news",
                 "options": {"blogdescription": "Art for everyone in Northfield", "timezone_string": "America/Chicago",
                             "elementor_disable_color_schemes": "yes", "elementor_disable_typography_schemes": "yes",
                             "elementor_onboarded": True}},
        "users": users, "terms": terms, "media": med, "forms": forms, "posts": pages + posts,
        "venues": venues, "events": events, "redirects": redirects,
        "menus": [{"name": "Primary", "location": "menu-1", "items": menu}],
    }
