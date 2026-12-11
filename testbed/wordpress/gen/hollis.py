"""Hollis & Grant: consultancy site built on custom post types (CPT UI) and custom fields (SCF), AIOSEO, WPForms Lite, Members."""
from common import *
from text import Text

V = {
    "client": ["a regional hospital network", "a mid-size credit union", "a state transit agency", "a family-owned food brand",
               "a university library system", "a logistics startup", "a county water utility", "a national charity"],
    "service": ["digital strategy", "data platforms", "service design", "change management", "procurement reform",
                "customer research", "cloud migration", "operating model design"],
    "outcome": ["cut processing time by {pct} percent", "saved {money} a year", "doubled online applications",
                "reduced call volumes by {pct} percent", "launched in {n} weeks", "moved {big} records without downtime"],
    "title_post": ["What we learned from {n} {service} projects", "{service}: a practical guide", "Why {service} projects stall",
                   "Five questions to ask before {service}", "How {client} approached {service}", "The case for slower {service}",
                   "Hiring for {service} in {month}", "Notes from our {month} offsite"],
    "title_case": ["How {client} {outcome}", "{service} for {client}", "Rebuilding {service} at {client}"],
    "title_resource": ["{service} checklist", "A template for {service} business cases", "{service} maturity model",
                       "Webinar recording: {service} in practice", "Report: the state of {service} in {month}"],
    "para": ["Our team worked with {client} for {n} months on {service}.",
             "The brief was simple to state and hard to deliver: {outcome}.",
             "{person}, who led the work, says the turning point was getting frontline staff in the room early.",
             "We started with {n} interviews and a week of shadowing before writing a single requirement.",
             "Most {service} programmes fail on sequencing, not technology.",
             "By the end of the engagement, the client had {outcome}.",
             "We publish our methods because we think the sector gets better when everyone shares.",
             "Budgets for {service} have grown {pct} percent since 2022, but outcomes haven't kept pace.",
             "The hardest part was retiring the old process, not building the new one.",
             "If you are planning something similar, start small and measure from week one."],
    "subheads": ["The challenge", "Our approach", "Results", "What we'd do differently", "Key takeaways"],
    "quotes": ["They listened before they recommended anything.", "The best money we spent all year.",
               "Hollis & Grant made a hard change feel manageable."],
    "list_items": ["Stakeholder interviews", "Current-state mapping", "{service} roadmap", "Pilot in {n} weeks",
                   "Benefits tracking", "Handover and training"],
    "comments": ["Useful read, thanks.", "Would love a follow-up on {service}."],
    "replies": ["Thanks {first}, one is coming in {month}."],
}

INDUSTRIES = ["healthcare", "financial-services", "public-sector", "higher-education", "nonprofit", "retail"]
SERVICES = ["strategy", "technology", "research", "operations"]
OFFICES = [("chicago", "Chicago", "233 S Wacker Dr, Chicago, IL"), ("denver", "Denver", "1801 California St, Denver, CO"),
           ("boston", "Boston", "100 Federal St, Boston, MA"), ("remote", "Remote", "")]


def cpt(name, label, singular, slug_, supports, archive=True, hierarchical=False, taxes=()):
    t = lambda b: "true" if b else "false"
    return {"name": name, "label": label, "singular_label": singular, "description": "", "public": "true",
            "publicly_queryable": "true", "show_ui": "true", "show_in_nav_menus": "true", "show_in_rest": "true",
            "rest_base": "", "has_archive": t(archive), "has_archive_string": "", "exclude_from_search": "false",
            "capability_type": "post", "hierarchical": t(hierarchical), "rewrite": "true", "rewrite_slug": slug_,
            "rewrite_withfront": "true", "query_var": "true", "menu_position": "", "show_in_menu": "true",
            "supports": supports, "taxonomies": list(taxes), "labels": {}, "custom_supports": "", "register_meta_box_cb": None}


def ctax(name, label, singular, slug_, objects, hierarchical=True):
    return {"name": name, "label": label, "singular_label": singular, "description": "", "public": "true",
            "publicly_queryable": "true", "hierarchical": "true" if hierarchical else "false", "show_ui": "true",
            "show_in_menu": "true", "show_in_nav_menus": "true", "query_var": "true", "rewrite": "true",
            "rewrite_slug": slug_, "rewrite_withfront": "1", "show_admin_column": "true", "show_in_rest": "true",
            "rest_base": "", "show_in_quick_edit": "", "labels": {}, "object_types": objects}


def f(key, name, label, type_, **kw):
    return {"key": key, "name": name, "label": label, "type": type_, **kw}


def loc(pt):
    return [[{"param": "post_type", "operator": "==", "value": pt}]]


FIELD_GROUPS = [
    {"key": "group_case", "title": "Case study details", "location": loc("case_study"), "show_in_rest": 1, "active": True,
     "fields": [f("field_case_client", "client_name", "Client", "text"),
                f("field_case_year", "project_year", "Year", "number"),
                f("field_case_summary", "summary", "Summary", "textarea"),
                f("field_case_metrics", "metrics", "Metrics", "repeater", layout="table", sub_fields=[
                    f("field_case_metric_value", "value", "Value", "text"), f("field_case_metric_label", "label", "Label", "text")]),
                f("field_case_quote", "testimonial", "Client quote", "textarea"),
                f("field_case_quote_by", "testimonial_by", "Quote by", "text"),
                f("field_case_team", "team", "Team", "relationship", post_type=["team_member"], return_format="id"),
                f("field_case_hero", "hero_image", "Hero image", "image", return_format="id"),
                f("field_case_sections", "sections", "Page sections", "flexible_content", layouts={
                    "layout_text": {"key": "layout_text", "name": "text_block", "label": "Text", "display": "block",
                                    "sub_fields": [f("field_fc_text", "body", "Body", "wysiwyg")]},
                    "layout_image": {"key": "layout_image", "name": "image_block", "label": "Image", "display": "block",
                                     "sub_fields": [f("field_fc_image", "image", "Image", "image", return_format="id"),
                                                    f("field_fc_caption", "caption", "Caption", "text")]},
                    "layout_stats": {"key": "layout_stats", "name": "stat_row", "label": "Stat", "display": "block",
                                     "sub_fields": [f("field_fc_stat", "stat", "Stat", "text"), f("field_fc_stat_label", "stat_label", "Label", "text")]}})]},
    # Team fields are deliberately NOT shown in REST, as on most ACF sites
    {"key": "group_team", "title": "Team member", "location": loc("team_member"), "show_in_rest": 0, "active": True,
     "fields": [f("field_team_title", "job_title", "Job title", "text"), f("field_team_email", "email", "Email", "email"),
                f("field_team_linkedin", "linkedin", "LinkedIn", "url"), f("field_team_photo", "photo", "Photo", "image", return_format="id"),
                f("field_team_leader", "is_partner", "Partner?", "true_false", ui=1)]},
    {"key": "group_office", "title": "Office", "location": loc("location"), "show_in_rest": 1, "active": True,
     "fields": [f("field_office_address", "address", "Address", "textarea"), f("field_office_phone", "phone", "Phone", "text"),
                f("field_office_hours", "hours", "Opening hours", "repeater", sub_fields=[
                    f("field_office_days", "days", "Days", "text"), f("field_office_times", "times", "Times", "text")])]},
    {"key": "group_resource", "title": "Resource", "location": loc("resource"), "show_in_rest": 0, "active": True,
     "fields": [f("field_res_type", "resource_type", "Type", "select", choices={"guide": "Guide", "template": "Template", "webinar": "Webinar", "report": "Report"}),
                f("field_res_gated", "gated", "Requires sign-up", "true_false"),
                f("field_res_url", "download_url", "Download URL", "url"),
                f("field_res_date", "published_on", "Published on", "date_picker", display_format="F j, Y", return_format="Ymd")]},
]


def build():
    tx = Text(5, V)
    r = tx.r
    dom = "hollisgrant.example.com"
    users = [
        {"login": "ops", "email": f"ops@{dom}", "first": "Grace", "last": "Hollis", "role": "administrator", "password": "modern",
         "registered": "2019-02-01 09:00:00"},
        {"login": "marketing", "email": f"marketing@{dom}", "first": "Theo", "last": "Grant", "role": "editor", "password": "phpass",
         "registered": "2019-02-04 09:00:00"},
        {"login": "kmensah", "email": f"kofi.mensah@{dom}", "first": "Kofi", "last": "Mensah", "role": "content_manager",
         "registered": "2022-09-01 09:00:00", "password": "modern"},
        {"login": "freelance-writer", "email": "writer@inkwell.example.net", "first": "Lena", "last": "Walsh", "role": "author",
         "registered": "2023-03-01 09:00:00"},
        {"login": "agency-dev", "email": "dev@studio.example.net", "first": "Studio", "last": "Dev", "role": "administrator",
         "registered": "2019-01-20 09:00:00"},
    ]
    dates = spread(r, 300, "2019-03-01", "2026-12-05")
    subjects = ["team workshop", "whiteboard session", "office interior", "client meeting", "laptop and notes", "city skyline",
                "conference talk", "portrait of consultant", "sticky notes wall", "data dashboard", "handshake", "train station"]
    med = media(r, 60, 100, subjects, dates[::5], author="marketing", alt_rate=0.7)
    terms = [{"tax": "industry", "slug": s, "name": s.replace("-", " ").title()} for s in INDUSTRIES]
    terms += [{"tax": "service_line", "slug": s, "name": s.title()} for s in SERVICES]
    terms += [{"tax": "category", "slug": s, "name": s.title()} for s in ["insights", "news", "careers"]]
    posts = []
    team_keys = []
    # 40 team members
    for i in range(40):
        name = tx.person()
        k = f"team{i}"
        team_keys.append(k)
        posts.append({"key": k, "type": "team_member", "title": name, "date": "2020-01-01 09:00:00", "menu_order": i,
                      "content": render([{"t": "p", "text": tx.para("post", (2, 3))}]), "featured": 7 + i % 10,
                      "terms": {"service_line": [r.choice(SERVICES)], "office": [r.choice(OFFICES)[0]]},
                      "acf": {"field_team_title": r.choice(["Partner", "Director", "Principal", "Senior Consultant", "Consultant", "Analyst"]),
                              "field_team_email": f"{slug(name).replace('-', '.')}@{dom}",
                              "field_team_linkedin": f"https://www.linkedin.com/in/{slug(name)}",
                              "field_team_photo": f"%%IMG_ID:{7 + i % 10}%%", "field_team_leader": 1 if i < 5 else 0}})
    for k, label, addr in OFFICES:
        posts.append({"key": f"office-{k}", "type": "location", "title": label, "slug": k, "date": "2020-01-01 09:00:00",
                      "content": render([{"t": "p", "text": tx.para("post", (1, 2))}]),
                      "acf": {"field_office_address": addr, "field_office_phone": "" if k == "remote" else f"+1 555 01{r.randint(10, 99)}",
                              "field_office_hours": [] if k == "remote" else [{"field_office_days": "Mon to Thu", "field_office_times": "8:30 to 6"},
                                                                               {"field_office_days": "Fri", "field_office_times": "8:30 to 4"}]}})
    # 80 case studies, 100 resources, 75 blog posts
    for i, d in enumerate(dates[:80]):
        t = tx.title("case")
        hero = r.randrange(len(med))
        secs = [{"acf_fc_layout": "text_block", "field_fc_text": f"<p>{tx.para('post')}</p><p>{tx.para('post')}</p>"},
                {"acf_fc_layout": "image_block", "field_fc_image": f"%%IMG_ID:{r.randrange(len(med))}%%", "field_fc_caption": tx.fill("{service} workshop")},
                {"acf_fc_layout": "stat_row", "field_fc_stat": f"{r.randint(12, 80)}%", "field_fc_stat_label": "faster processing"}]
        r.shuffle(secs)
        posts.append({"key": f"case{i}", "type": "case_study", "title": t, "date": fmt(d), "author": r.choice(["marketing", "kmensah"]),
                      "status": "draft" if i == 79 else "publish", "content": "", "excerpt": tx.para("post", (1, 1)), "featured": hero,
                      "terms": {"industry": r.sample(INDUSTRIES, r.choice([1, 1, 2])), "service_line": r.sample(SERVICES, r.choice([1, 2]))},
                      "acf": {"field_case_client": tx.fill("{client}").replace("a ", "", 1).title(), "field_case_year": int(fmt(d)[:4]),
                              "field_case_summary": tx.para("post", (2, 2)),
                              "field_case_metrics": [{"field_case_metric_value": f"{r.randint(10, 90)}%", "field_case_metric_label": tx.fill("{service} cost")}
                                                     for _ in range(r.randint(1, 4))],
                              "field_case_quote": tx.fill(r.choice(V["quotes"])), "field_case_quote_by": tx.person(),
                              "field_case_team": [f"%%POSTID:{k}%%" for k in r.sample(team_keys, 3)],
                              "field_case_hero": f"%%IMG_ID:{hero}%%", "field_case_sections": secs},
                      "seo": {"plugin": "aioseo", "title": f"{t} | Case study", "desc": tx.para("post", (1, 1))[:150], "focus": tx.fill("{service}")}})
    for i, d in enumerate(dates[80:180]):
        t = tx.title("resource")
        posts.append({"key": f"res{i}", "type": "resource", "title": t, "date": fmt(d), "author": "marketing",
                      "content": render([{"t": "p", "text": tx.para("post")}, {"t": "button", "text": "Download", "href": "https://files.example.com/r.pdf"}]),
                      "terms": {"service_line": [r.choice(SERVICES)], "industry": [r.choice(INDUSTRIES)]},
                      "acf": {"field_res_type": r.choice(["guide", "template", "webinar", "report"]), "field_res_gated": 1 if r.random() < 0.4 else 0,
                              "field_res_url": f"https://files.example.com/{slug(t)}.pdf", "field_res_date": d.strftime("%Y%m%d")},
                      **({"seo": {"plugin": "aioseo", "desc": tx.para("post", (1, 1))[:150]}} if r.random() < 0.5 else {})})
    for i, d in enumerate(dates[180:255]):
        t = tx.title("post")
        blocks = tx.body("post", paras=(4, 7), photos=len(med))
        if i % 10 == 3:
            blocks.append({"t": "p", "text": f'See how we did it for <a href="%%LINK:case{r.randrange(79)}%%">one of our clients</a>.'})
        posts.append({"key": f"post{i}", "type": "post", "title": t, "date": fmt(d), "author": r.choice(["marketing", "kmensah", "freelance-writer"]),
                      "content": render(blocks, media_list=med), "featured": r.randrange(len(med)),
                      "terms": {"category": [r.choice(["insights", "insights", "news", "careers"])]},
                      "comments": comments(tx, d, r.choice([0, 0, 0, 1]), [users[1]]),
                      "seo": {"plugin": "aioseo", "title": f"{t} | Hollis & Grant", "desc": tx.para("post", (1, 1))[:150]}})
    forms = [{"key": "contact", "plugin": "wpforms", "title": "New business enquiry", "submit": "Get in touch",
              "fields": [{"type": "name", "label": "Name", "format": "first-last", "required": True},
                         {"type": "email", "label": "Work email", "required": True},
                         {"type": "text", "label": "Organisation"},
                         {"type": "select", "label": "Service", "choices_list": [s.title() for s in SERVICES]},
                         {"type": "select", "label": "Budget", "choices_list": ["Under $50k", "$50k to $250k", "Over $250k", "Not sure yet"]},
                         {"type": "textarea", "label": "How can we help?", "required": True}]},
             {"key": "gate", "plugin": "wpforms", "title": "Resource download", "submit": "Download",
              "fields": [{"type": "email", "label": "Email", "required": True}, {"type": "checkbox", "label": "Consent", "choices_list": ["Send me the monthly newsletter"]}]}]
    pg = lambda key, title, blocks, parent=None: {k: v for k, v in {
        "key": key, "type": "page", "title": title, "slug": slug(title), "date": "2019-02-10 10:00:00", "parent": parent,
        "content": render(blocks, media_list=med), "seo": {"plugin": "aioseo", "desc": tx.para("post", (1, 1))[:150]}}.items() if v is not None}
    P = lambda n=1: [{"t": "p", "text": tx.para("post")} for _ in range(n)]
    pages = [pg("home", "Home", [{"t": "img", "n": 0}] + P(2) + [{"t": "button", "text": "See our work", "href": "/work/"}]),
             pg("about", "About", P(3)), pg("leadership", "Leadership", P(1), "about"), pg("careers", "Careers", P(3), "about"),
             pg("services", "Services", P(2) + [{"t": "list", "items": [s.title() for s in SERVICES]}]),
             *[pg(f"svc-{s}", s.title(), P(3), "services") for s in SERVICES],
             pg("contact", "Contact", P(1) + [{"t": "short", "code": '[wpforms id="%%FORM:contact%%" title="false"]'}]),
             pg("insights", "Insights", []), pg("privacy", "Privacy Notice", P(5))]
    redirects = [{"from": "/our-work/", "to": "/work/"}, {"from": "/people/", "to": "/team/"},
                 {"from": r"^/case-studies/(.*)$", "to": "/work/$1", "regex": True},
                 {"from": r"^/blog/(\d{4})/(\d{2})/(.*)$", "to": "/$3", "regex": True},
                 {"from": "/services/digital/", "to": "/services/technology/"}, {"from": "/denver-office/", "to": "/offices/denver/"}]
    menu = [{"title": "Work", "archive": "case_study"},
            {"title": "Services", "post": "services", "children": [{"title": s.title(), "post": f"svc-{s}"} for s in SERVICES]},
            {"title": "Industries", "url": "#", "children": [{"title": s.replace("-", " ").title(), "term": f"industry:{s}"} for s in INDUSTRIES]},
            {"title": "Insights", "post": "insights", "children": [{"title": "Resources", "archive": "resource"}]},
            {"title": "About", "post": "about", "children": [{"title": "Team", "archive": "team_member"}, {"title": "Careers", "post": "careers"}]},
            {"title": "Contact", "post": "contact"}]
    return {
        "setup": {"cptui": {"post_types": {
            "case_study": cpt("case_study", "Case Studies", "Case Study", "work", ["title", "editor", "thumbnail", "excerpt", "revisions"], taxes=["industry", "service_line"]),
            "team_member": cpt("team_member", "Team", "Team Member", "team", ["title", "editor", "thumbnail", "page-attributes"]),
            "location": cpt("location", "Offices", "Office", "offices", ["title", "editor"], archive=False),
            "resource": cpt("resource", "Resources", "Resource", "resources", ["title", "editor", "thumbnail"])},
            "taxonomies": {"industry": ctax("industry", "Industries", "Industry", "industry", ["case_study", "resource"]),
                           "service_line": ctax("service_line", "Service lines", "Service line", "service-line", ["case_study", "team_member", "resource"]),
                           "office": ctax("office", "Offices", "Office", "office-tag", ["team_member"], hierarchical=False)}},
            "field_groups": FIELD_GROUPS,
            "roles": [{"name": "content_manager", "label": "Content Manager",
                       "caps": {"read": True, "edit_posts": True, "edit_others_posts": True, "publish_posts": True, "edit_pages": True,
                                "edit_published_posts": True, "upload_files": True, "delete_posts": True, "manage_categories": True,
                                "aioseo_page_analysis": True, "wpforms_view_entries": True}}]},
        "site": {"permalink": "/%category%/%postname%/", "front": "home", "blog": "insights",
                 "options": {"blogdescription": "Strategy and delivery for organisations that serve people", "timezone_string": "America/Chicago"}},
        "users": users, "terms": terms + [{"tax": "office", "slug": k, "name": label} for k, label, _ in OFFICES],
        "media": med, "forms": forms, "posts": pages + posts, "redirects": redirects,
        "menus": [{"name": "Main", "location": "primary", "items": menu},
                  {"name": "Footer", "location": "footer", "items": [{"title": "Privacy", "post": "privacy"}, {"title": "Careers", "post": "careers"}]}],
    }
