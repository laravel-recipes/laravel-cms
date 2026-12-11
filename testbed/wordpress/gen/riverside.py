"""Riverside Community Pantry: small non-profit on Astra, Classic Editor, Yoast, CF7, GiveWP, Wordfence."""
from common import *
from text import Text

V = {
    "program": ["the Saturday pantry", "the mobile market", "Backpack Fridays", "the senior delivery route",
                "the community garden", "the holiday meal drive", "the diaper bank", "the cooking class series"],
    "partner": ["Riverside Methodist", "Harbor Freight Grocers", "the county food bank", "Lincoln Elementary",
                "the Rotary Club", "Green Valley Farms", "St. Anne's Parish", "the public library"],
    "item": ["canned tuna", "peanut butter", "rice", "fresh produce", "infant formula", "cereal", "pasta sauce",
             "shelf-stable milk", "toiletries", "winter coats"],
    "title_post": ["Thank you to {partner}", "{program} returns this {month}", "Volunteer spotlight: {person}",
                   "We served {big} neighbors last quarter", "Urgent need: {item}", "Notes from {program}",
                   "How {partner} is helping us grow", "Holiday hours and {program}", "{month} update from the pantry",
                   "Meet our new board members", "Food drive results: {big} pounds collected",
                   "What a {money} grant means for {program}", "Why we're expanding {program}"],
    "para": ["Every week, {program} welcomes families from across the east side of Riverside.",
             "Thanks to {partner}, we were able to stock {n} pallets of {item} this month.",
             "Our volunteers logged {big} hours last year, which is the equivalent of {n} full-time staff.",
             "{person} has been volunteering with us since 2019 and now leads the {day} shift.",
             "Demand at {program} rose {pct} percent compared with the same month last year.",
             "If you can give an hour on {day} mornings, we would love to have you.",
             "The most requested items right now are {item} and {item}.",
             "A gift of {money} covers a month of fresh produce for {program}.",
             "We could not do this without the generosity of {partner} and dozens of neighbors.",
             "Everyone is welcome; there is no paperwork beyond a first name and a zip code.",
             "Our board approved a plan to extend {program} hours into the evening starting in {month}.",
             "Drop-offs are accepted Tuesday through Thursday between 9 and 3 at the side door.",
             "Last {month}, a group from {partner} packed {big} meal kits in a single afternoon."],
    "subheads": ["How you can help", "What we need this month", "By the numbers", "Upcoming dates"],
    "quotes": ["Nobody in this town should have to choose between groceries and rent.",
               "The pantry treated me like a neighbor, not a case number.",
               "I came for food and stayed to volunteer."],
    "list_items": ["{item}", "{item}", "Volunteers for {day} mornings", "Reusable grocery bags",
                   "Gift cards for fresh produce", "Drivers for the senior route"],
    "comments": ["Thank you for everything you do!", "Is the pantry open on {day} this week?",
                 "Our church group would love to help with {program}.", "So proud of this team."],
    "replies": ["Yes, we're open {day} from 9 to noon.", "Thank you, {first}! Please use the volunteer form."],
}


def build():
    tx = Text(2, V)
    r = tx.r
    dom = "riverside-pantry.example.org"
    users = [
        {"login": "dlopez", "email": f"dana.lopez@{dom}", "first": "Dana", "last": "Lopez", "role": "administrator",
         "bio": "Executive director.", "password": "phpass", "registered": "2017-04-03 09:00:00"},
        {"login": "mkim", "email": f"min.kim@{dom}", "first": "Min", "last": "Kim", "role": "editor",
         "bio": "Volunteer coordinator.", "password": "modern", "registered": "2019-09-12 13:00:00"},
        {"login": "jreyes", "email": f"jo.reyes@{dom}", "first": "Jo", "last": "Reyes", "role": "author",
         "bio": "Board member and newsletter writer.", "registered": "2021-02-01 18:00:00"},
        {"login": "intern2025", "email": f"intern@{dom}", "first": "Avery", "last": "Shaw", "role": "contributor",
         "registered": "2025-06-01 10:00:00"},
    ]
    dates = spread(r, 40, "2019-03-01", "2026-11-25")
    subjects = ["volunteers sorting cans", "fresh produce table", "families in line", "warehouse shelves",
                "community garden beds", "holiday meal boxes", "delivery van", "volunteer group photo",
                "donated coats", "kids with backpacks", "food drive bins", "cooking class"]
    med = media(r, 24, 40, subjects, dates, author="mkim", alt_rate=0.5, caption_rate=0.4)
    cats = [("news", "News"), ("events", "Events"), ("volunteers", "Volunteers"), ("impact", "Impact")]
    terms = [{"tax": "category", "slug": s, "name": n} for s, n in cats]
    forms = [
        {"key": "contact", "plugin": "cf7", "title": "Contact form", "recipient": f"info@{dom}",
         "subject": "Website message from [your-name]",
         "markup": "<label> Your name\n    [text* your-name autocomplete:name] </label>\n\n<label> Your email\n"
                   "    [email* your-email autocomplete:email] </label>\n\n<label> Subject\n    [text* your-subject] </label>\n\n"
                   "<label> Your message (optional)\n    [textarea your-message] </label>\n\n[submit \"Send\"]"},
        {"key": "volunteer", "plugin": "cf7", "title": "Volunteer sign-up", "recipient": f"volunteer@{dom}",
         "subject": "New volunteer: [your-name]",
         "markup": "<label> Full name\n    [text* your-name] </label>\n\n<label> Email\n    [email* your-email] </label>\n\n"
                   "<label> Phone\n    [tel your-phone] </label>\n\n<label> When can you help?\n"
                   "    [checkbox shifts use_label_element \"Tuesday morning\" \"Thursday evening\" \"Saturday pantry\" \"Senior delivery\"] </label>\n\n"
                   "<label> Are you 16 or older?\n    [radio age default:1 \"Yes\" \"No\"] </label>\n\n"
                   "[acceptance waiver] I agree to the volunteer waiver. [/acceptance]\n\n[submit \"Sign me up\"]"},
        {"key": "donate", "plugin": "give", "title": "Feed a Neighbor", "levels": [25, 50, 100, 250],
         "goal": 15000, "raised": 9840, "content": "Every $1 provides three meals."},
    ]
    posts = []
    for i, d in enumerate(dates):
        blocks = tx.body("post", paras=(3, 5), photos=len(med))
        status = "publish"
        if i == len(dates) - 1:
            status = "draft"
        elif i == len(dates) - 2:
            status = "pending"
        title = tx.title("post")
        p = {"key": f"news{i}", "type": "post", "title": title, "date": fmt(d), "status": status,
             "author": r.choice(["dlopez", "mkim", "jreyes", "jreyes"]) if status == "publish" else "intern2025",
             "content": render(blocks, classic=True, media_list=med),
             "terms": {"category": [r.choice(cats)[0]]},
             "comments": comments(tx, d, r.choice([0, 0, 0, 1, 2]), [users[1]], statuses=[("1", 6), ("0", 1), ("spam", 1)]),
             "seo": {"plugin": "yoast", "focus": title.split(":")[0].lower()[:30],
                     "desc": tx.para("post", (1, 1))[:150] if r.random() < 0.7 else ""}}
        if r.random() < 0.7:
            p["featured"] = r.randrange(len(med))
        posts.append(p)
    pg = lambda key, title, paras, parent=None, extra=(), d="2019-02-20 10:00:00", seo=True: {
        "key": key, "type": "page", "title": title, "slug": slug(title), "date": d, "parent": parent,
        "content": render(list(extra) + [{"t": "p", "text": tx.para("post")} for _ in range(paras)], classic=True, media_list=med),
        **({"seo": {"plugin": "yoast", "title": f"{title} %%sep%% %%sitename%%", "desc": tx.para("post", (1, 1))[:150]}} if seo else {})}
    pages = [
        pg("home", "Home", 2, extra=[{"t": "img", "n": 2}, {"t": "short", "code": '[give_form id="%%FORM:donate%%" show_title="true" display_style="button"]'}]),
        pg("news", "News", 0, seo=False),
        pg("about", "About Us", 3),
        pg("mission", "Our Mission", 2, parent="about"),
        pg("history", "Our History", 4, parent="about"),
        pg("board", "Board of Directors", 1, parent="about",
           extra=[{"t": "list", "items": [f"{tx.person()}, {role}" for role in ["Chair", "Treasurer", "Secretary", "Member", "Member"]]}]),
        pg("staff", "Staff", 2, parent="about"),
        pg("financials", "Annual Reports", 1, parent="about",
           extra=[{"t": "list", "items": ["2023 Annual Report (PDF)", "2024 Annual Report (PDF)", "2025 Annual Report (PDF)", "Form 990"]}]),
        pg("get-food", "Get Food", 2, extra=[{"t": "h2", "text": "Pantry hours"}, {"t": "list", "items": ["Tuesday 9am to noon", "Thursday 4pm to 7pm", "Saturday 8am to 11am"]}]),
        pg("mobile", "Mobile Market Schedule", 2, parent="get-food"),
        pg("seniors", "Senior Home Delivery", 2, parent="get-food"),
        pg("snap", "SNAP and WIC Help", 3, parent="get-food"),
        pg("other-help", "Other Resources", 1, parent="get-food",
           extra=[{"t": "list", "items": ["211 helpline", "County housing assistance", "Free tax preparation", "Utility bill help"]}]),
        pg("volunteer", "Volunteer", 2, extra=[{"t": "short", "code": '[contact-form-7 id="%%FORM:volunteer%%" title="Volunteer sign-up"]'}]),
        pg("groups", "Group Volunteering", 2, parent="volunteer"),
        pg("faq-vol", "Volunteer FAQ", 4, parent="volunteer"),
        pg("donate", "Donate", 2, extra=[{"t": "short", "code": '[give_form id="%%FORM:donate%%"]'}]),
        pg("donate-food", "Donate Food", 2, parent="donate", extra=[{"t": "h2", "text": "Most needed items"}, {"t": "list", "items": ["Canned protein", "Peanut butter", "Whole grain cereal", "Diapers (sizes 4 to 6)"]}]),
        pg("monthly", "Give Monthly", 1, parent="donate"),
        pg("sponsors", "Our Sponsors", 2, parent="donate"),
        pg("events", "Events", 2),
        pg("contact", "Contact", 1, extra=[{"t": "short", "code": '[contact-form-7 id="%%FORM:contact%%" title="Contact form"]'}]),
        pg("privacy", "Privacy Policy", 5, d="2020-01-10 10:00:00", seo=False),
        pg("thanks", "Thank You", 1, seo=False),
        {"key": "board-portal", "type": "page", "title": "Board Portal", "slug": "board-portal", "date": "2022-05-01 10:00:00",
         "password": "riverside-board", "content": render([{"t": "p", "text": "Minutes and agendas for board members."}], classic=True)},
    ]
    pages[-2]["seo"] = {"plugin": "yoast", "noindex": True}
    pages = [{k: v for k, v in p.items() if v is not None} for p in pages]
    menu = [{"title": "Get Food", "post": "get-food", "children": [{"title": "Mobile Market", "post": "mobile"},
                                                                    {"title": "Senior Delivery", "post": "seniors"},
                                                                    {"title": "SNAP and WIC", "post": "snap"}]},
            {"title": "Volunteer", "post": "volunteer"},
            {"title": "About", "post": "about", "children": [{"title": "Mission", "post": "mission"},
                                                             {"title": "Board", "post": "board"},
                                                             {"title": "Annual Reports", "post": "financials"}]},
            {"title": "News", "post": "news"},
            {"title": "Donate", "post": "donate"}]
    footer = [{"title": "Contact", "post": "contact"}, {"title": "Privacy", "post": "privacy"},
              {"title": "Facebook", "url": "https://www.facebook.com/example"}]
    return {
        "site": {"permalink": "/%postname%/", "front": "home", "blog": "news",
                 "options": {"blogdescription": "Feeding neighbors on the east side since 2009", "posts_per_page": 8,
                             "default_comment_status": "open", "comment_moderation": 1, "timezone_string": "America/Chicago"},
                 "options_merge": {"wpseo_titles": {"separator": "sc-dash", "company_name": "Riverside Community Pantry",
                                                    "company_or_person": "company"}}},
        "users": users, "terms": terms, "media": med, "forms": forms, "posts": pages + posts,
        "menus": [{"name": "Main menu", "location": "primary", "items": menu},
                  {"name": "Footer", "location": "footer_menu", "items": footer}],
    }
