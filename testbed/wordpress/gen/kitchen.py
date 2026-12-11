"""Kitchen Sink Co.: agency-built shop and content site with ~25 plugins: Elementor, WooCommerce, Yoast, ACF, three form plugins."""
from common import *
from text import Text
from northfield import El, fallback

V = {
    "product": ["cast iron skillet", "linen apron", "chef's knife", "wooden spoon set", "enamel dutch oven", "copper saucepan",
                "olive wood board", "stoneware mixing bowl", "spice grinder", "bread proofing basket", "pasta roller",
                "ceramic teapot", "carbon steel wok", "herb scissors", "marble mortar and pestle", "bamboo steamer"],
    "adj": ["hand-forged", "small-batch", "heirloom", "everyday", "professional", "classic", "Nordic", "Japanese-style"],
    "title_post": ["How to season a {product}", "The {adj} {product}, reviewed", "Gift guide: {n} kitchen essentials",
                   "Behind the scenes with our {product} maker", "Why we stopped selling non-stick", "Recipe: one-pan dinners",
                   "Caring for your {product}", "{month} new arrivals"],
    "para": ["Every {product} we stock is tested in our own kitchen for at least {n} weeks.",
             "Our {adj} range is made by a family workshop that has been at it since 1962.",
             "Most customers tell us the {product} becomes the thing they reach for first.",
             "Shipping is free on orders over $75, and returns are free for {n} days.",
             "{person} from our customer team wrote this guide after answering the same question {n} times.",
             "Hand wash, dry immediately, and oil lightly; that's really all there is to it.",
             "We've sold {big} of these since launch, with a return rate under {pct} percent.",
             "If you only buy one thing this year, make it a good {product}."],
    "subheads": ["What you need", "Step by step", "Our verdict", "Care tips"],
    "quotes": ["The best kitchen tool I own.", "Worth every penny."],
    "list_items": ["A clean {product}", "Neutral oil", "Paper towels", "An oven at 450°F", "Patience"],
    "comments": ["Ordered one last week, love it!", "Does the {product} work on induction?", "Great guide, thanks."],
    "replies": ["Yes, it works on every hob including induction.", "Thanks {first}!"],
}

CATS = [("cookware", "Cookware"), ("knives", "Knives"), ("tableware", "Tableware"), ("textiles", "Textiles"), ("gifts", "Gifts")]


def build():
    tx = Text(6, V)
    r = tx.r
    el = El(r)
    dom = "kitchensink.example.com"
    users = [
        {"login": "owner", "email": f"owner@{dom}", "first": "Priya", "last": "Lund", "role": "administrator", "password": "modern",
         "registered": "2020-06-01 09:00:00"},
        {"login": "shopmanager", "email": f"shop@{dom}", "first": "Sam", "last": "Carver", "role": "shop_manager", "password": "phpass",
         "registered": "2021-03-01 09:00:00"},
        {"login": "blog", "email": f"blog@{dom}", "first": "Wren", "last": "Delaney", "role": "editor", "registered": "2021-05-01 09:00:00"},
        {"login": "seo-contractor", "email": "seo@rankers.example.net", "first": "Oscar", "last": "Kaur", "role": "editor",
         "registered": "2024-01-10 09:00:00"},
        {"login": "agency", "email": "support@buildco.example.net", "first": "Build", "last": "Co", "role": "administrator",
         "registered": "2020-05-20 09:00:00"},
    ]
    customers = []
    for i in range(40):
        u = user(r, "customer", "customers.example.net", password=("modern" if i % 4 == 0 else "phpass" if i % 4 == 1 else None),
                 registered=fmt(spread(r, 1, "2021-01-01", "2026-11-01")[0]))
        u["login"] += str(i)
        customers.append(u)
    dates = spread(r, 40, "2021-02-01", "2026-12-01")
    subjects = ["cast iron skillet", "kitchen counter", "chef's knife on board", "table setting", "linen aprons", "copper pans",
                "bread and bowl", "spice jars", "teapot and cups", "shop window", "workshop forge", "packaging"]
    med = media(r, 60, 120, subjects, dates, author="blog", alt_rate=0.5)
    terms = [{"tax": "product_cat", "slug": s, "name": n} for s, n in CATS]
    terms += [{"tax": "category", "slug": s, "name": s.title()} for s in ["guides", "recipes", "news"]]
    terms += [{"tax": "tribe_events_cat", "slug": "class", "name": "Cooking class"}]
    products = []
    for i in range(50):
        name = f"{tx.fill('{adj}').capitalize()} {tx.fill('{product}')}"
        if any(p["name"] == name for p in products):
            name += f" No. {i}"
        price = r.choice([18, 24, 32, 45, 59, 75, 89, 120, 160, 240])
        p = {"key": f"prod{i}", "name": name, "slug": slug(name), "sku": f"KS-{1000 + i}", "price": str(price),
             "description": "".join(f"<p>{tx.para('post')}</p>" for _ in range(2)), "short": tx.para("post", (1, 1)),
             "cats": [r.choice(CATS)[0]] + (["gifts"] if r.random() < 0.2 else []), "stock": r.randint(0, 80),
             "image": r.randrange(len(med)), "date": fmt(spread(r, 1, "2021-01-01", "2026-10-01")[0])}
        if r.random() < 0.2:
            p["sale"] = str(round(price * 0.8))
        if i % 8 == 3:
            p["attribute"] = "Size"
            p["variations"] = {"Small": str(price), "Medium": str(price + 15), "Large": str(price + 30)}
        if r.random() < 0.7:
            p["seo"] = {"plugin": "yoast", "title": f"{name} | %%sitename%%", "desc": p["short"][:150], "focus": tx.fill("{product}")}
        products.append(p)
    states = [("IL", "Chicago", "60601"), ("NY", "Brooklyn", "11201"), ("CA", "Oakland", "94612"), ("TX", "Austin", "78701"),
              ("WA", "Seattle", "98101"), ("OR", "Portland", "97205")]
    orders = []
    for i, d in enumerate(spread(r, 200, "2022-01-01", "2026-12-08")):
        c = r.choice(customers)
        st, city, z = r.choice(states)
        orders.append({"customer": c["login"] if r.random() < 0.8 else "", "date": fmt(d),
                       "status": r.choice(["completed"] * 14 + ["processing", "processing", "on-hold", "refunded", "cancelled", "failed"]),
                       "lines": [[r.randrange(50), r.choice([1, 1, 1, 2, 3])] for _ in range(r.choice([1, 1, 2, 3]))],
                       "address": {"first_name": c["first"], "last_name": c["last"], "address_1": f"{r.randint(10, 999)} Main St",
                                   "city": city, "state": st, "postcode": z, "country": "US", "email": c["email"],
                                   "phone": f"555-01{r.randint(10, 99)}"}})
    forms = [
        {"key": "cf7", "plugin": "cf7", "title": "Wholesale enquiry", "recipient": f"wholesale@{dom}", "subject": "Wholesale: [your-name]",
         "markup": "<label> Name [text* your-name] </label>\n<label> Shop name [text shop] </label>\n<label> Email [email* your-email] </label>\n"
                   "<label> Expected monthly order [select volume \"Under $500\" \"$500 to $2,000\" \"Over $2,000\"] </label>\n[submit \"Send\"]"},
        {"key": "wpf", "plugin": "wpforms", "title": "Class booking", "submit": "Book",
         "fields": [{"type": "name", "label": "Name", "format": "simple", "required": True}, {"type": "email", "label": "Email", "required": True},
                    {"type": "select", "label": "Class", "choices_list": ["Knife skills", "Bread basics", "Wok cooking"]}]},
        {"key": "ninja", "plugin": "ninja", "title": "Contact Me", "existing": 1},
        {"key": "news", "plugin": "mc4wp", "title": "Newsletter",
         "markup": '<p><input type="email" name="EMAIL" placeholder="Email" required /> <input type="submit" value="Join" /></p>'},
    ]
    tables = [{"key": "sizes", "name": "Skillet size guide", "data": [["Size", "Diameter", "Serves", "Weight"],
                                                                      ["Small", "8 in", "1 to 2", "3.2 lb"], ["Medium", "10 in", "2 to 4", "5.1 lb"],
                                                                      ["Large", "12 in", "4 to 6", "7.4 lb"]]},
              {"key": "shipping", "name": "Shipping rates", "data": [["Zone", "Standard", "Express"], ["Contiguous US", "$6", "$18"],
                                                                     ["Alaska and Hawaii", "$15", "$35"], ["Canada", "$20", "$40"]]}]
    hero = lambda t, sub, n, btn=("Shop now", "/shop/"): el.box(
        el.heading(t, "h1"), el.text(f"<p>{sub}</p>"), el.button(*btn),
        settings={"background_background": "classic", "background_image": {"id": f"%%IMG_ID:{n}%%", "url": f"%%IMG_URL_FULL:{n}%%"},
                  "min_height": {"unit": "vh", "size": 60}})

    def epage(key, title, tree, parent=None):
        p = {"key": key, "type": "page", "title": title, "slug": slug(title), "date": "2020-06-10 10:00:00", "elementor": tree,
             "content": fallback(tree), "template": "elementor_header_footer",
             "seo": {"plugin": "yoast", "title": f"{title} %%sep%% %%sitename%%", "desc": tx.para("post", (1, 1))[:150]}}
        if parent:
            p["parent"] = parent
        return p
    pages = [
        epage("home", "Home", [hero("Tools for people who cook", "Built to last, chosen by cooks.", 0),
                               el.box(el.short('[smartslider3 slider="1"]')),
                               el.box(el.heading("Bestsellers"), el.short('[products limit="4" columns="4" best_selling="true"]')),
                               el.box(el.heading("From the journal"), el.text("<p>Guides, recipes and care tips.</p>")),
                               el.box(el.short('[mc4wp_form id="%%FORM:news%%"]'))]),
        epage("about", "Our Story", [hero("Our story", "A market stall in 2014, a workshop today.", 3, ("Meet the makers", "/makers/")),
                                     el.box(el.text("".join(f"<p>{tx.para('post')}</p>" for _ in range(3))))]),
        epage("wholesale", "Wholesale", [el.box(el.heading("Wholesale", "h1"), el.text(f"<p>{tx.para('post')}</p>"),
                                                el.short('[contact-form-7 id="%%FORM:cf7%%" title="Wholesale enquiry"]'))]),
        epage("classes", "Cooking Classes", [hero("Cooking classes", "Small groups in our Chicago kitchen.", 5, ("Book a class", "#book")),
                                             el.box(el.short('[wpforms id="%%FORM:wpf%%"]')), el.box(el.short('[tribe_events view="list"]'))]),
        epage("sale", "Winter Sale", [hero("Winter sale", "Up to 30% off cookware.", 8)]),
        {"key": "contact", "type": "page", "title": "Contact", "slug": "contact", "date": "2020-06-10 10:00:00",
         "content": render([{"t": "p", "text": "We answer within one working day."}, {"t": "short", "code": '[ninja_form id="%%FORM:ninja%%"]'}])},
        {"key": "sizes", "type": "page", "title": "Size Guide", "slug": "size-guide", "date": "2021-01-10 10:00:00",
         "content": render([{"t": "short", "code": '[table id="%%FORM:sizes%%" /]'}])},
        {"key": "shipping", "type": "page", "title": "Shipping and Returns", "slug": "shipping-returns", "date": "2021-01-10 10:00:00",
         "content": render([{"t": "p", "text": tx.para("post")}, {"t": "short", "code": '[table id="%%FORM:shipping%%" /]'}])},
        {"key": "journal", "type": "page", "title": "Journal", "slug": "journal", "date": "2021-01-10 10:00:00", "content": ""},
        {"key": "makers", "type": "page", "title": "Makers", "slug": "makers", "date": "2021-01-10 10:00:00", "parent": "about",
         "content": render([{"t": "p", "text": tx.para("post")}, {"t": "gallery", "ns": [9, 10, 11, 12]}], media_list=med)},
        {"key": "faq", "type": "page", "title": "FAQ", "slug": "faq", "date": "2021-01-10 10:00:00",
         "content": render(sum([[{"t": "h2", "text": q}, {"t": "p", "text": tx.para("post", (1, 2))}] for q in
                                ["Do you ship internationally?", "How do I season cast iron?", "Can I return a used item?", "Do you offer gift wrap?"]], []))},
    ]
    posts = []
    for i, d in enumerate(dates):
        t = tx.title("post")
        blocks = tx.body("post", paras=(3, 6), photos=len(med))
        if i % 5 == 1:
            blocks.append({"t": "short", "code": f'[product id="%%POSTID:prod{r.randrange(50)}%%"]'})
        p = {"key": f"post{i}", "type": "post", "title": t, "date": fmt(d), "author": r.choice(["blog", "blog", "seo-contractor"]),
             "content": render(blocks, media_list=med), "featured": r.randrange(len(med)),
             "terms": {"category": [r.choice(["guides", "recipes", "news"])]},
             "comments": comments(tx, d, r.choice([0, 1, 2]), [users[2]], statuses=[("1", 5), ("spam", 1)]),
             "seo": {"plugin": "yoast", "desc": tx.para("post", (1, 1))[:150], "focus": tx.fill("{product}")},
             "acf": {"field_ks_reading_time": r.randint(3, 12), "field_ks_difficulty": r.choice(["easy", "medium", "hard"]),
                     "field_ks_related_product": f"%%POSTID:prod{r.randrange(50)}%%"}}
        if i % 9 == 4:
            tree = [el.box(el.heading(t, "h1"), el.image(p["featured"]), el.text("".join(f"<p>{tx.para('post')}</p>" for _ in range(3))))]
            p["elementor"], p["content"] = tree, fallback(tree)
        posts.append(p)
    for i in range(12):
        posts.append({"key": f"testimonial{i}", "type": "testimonial", "title": tx.person(), "date": fmt(dates[i * 3]),
                      "content": f"<p>{tx.fill(r.choice(V['quotes']))} {tx.para('post', (1, 1))}</p>", "menu_order": i})
    venues = [{"key": "kitchen", "name": "Kitchen Sink Teaching Kitchen", "address": "500 W Fulton St", "city": "Chicago", "state": "IL", "zip": "60661"}]
    events = []
    for i, d in enumerate(spread(r, 10, "2026-09-01", "2027-04-30")):
        s = d.replace(hour=18, minute=0)
        events.append({"key": f"ev{i}", "title": r.choice(["Knife skills", "Bread basics", "Wok cooking"]) + " class",
                       "start": fmt(s), "end": fmt(s + dt.timedelta(hours=2)), "content": render([{"t": "p", "text": tx.para("post")}]),
                       "venue": "kitchen", "cost": "65", "cats": ["class"]})
    redirects = [{"from": "/store/", "to": "/shop/"}, {"from": r"^/products/(.*)$", "to": "/product/$1", "regex": True},
                 {"from": "/blog/", "to": "/journal/"}, {"from": "/black-friday/", "to": "/winter-sale/", "code": 302}]
    menu = [{"title": "Shop", "url": "/shop/", "children": [{"title": n, "term": f"product_cat:{s}"} for s, n in CATS]},
            {"title": "Classes", "post": "classes"}, {"title": "Journal", "post": "journal"},
            {"title": "About", "post": "about", "children": [{"title": "Makers", "post": "makers"}, {"title": "Wholesale", "post": "wholesale"}]},
            {"title": "Contact", "post": "contact"}]
    return {
        "setup": {"cptui": {"post_types": {"testimonial": {
            "name": "testimonial", "label": "Testimonials", "singular_label": "Testimonial", "public": "false", "publicly_queryable": "false",
            "show_ui": "true", "show_in_rest": "true", "has_archive": "false", "hierarchical": "false", "rewrite": "false",
            "query_var": "false", "exclude_from_search": "true", "show_in_menu": "true", "show_in_nav_menus": "false",
            "capability_type": "post", "supports": ["title", "editor", "page-attributes"], "taxonomies": [], "labels": {}}}},
            "field_groups": [{"key": "group_ks_post", "title": "Journal extras", "active": True, "show_in_rest": 0,
                              "location": [[{"param": "post_type", "operator": "==", "value": "post"}]],
                              "fields": [{"key": "field_ks_reading_time", "name": "reading_time", "label": "Reading time (min)", "type": "number"},
                                         {"key": "field_ks_difficulty", "name": "difficulty", "label": "Difficulty", "type": "select",
                                          "choices": {"easy": "Easy", "medium": "Medium", "hard": "Hard"}},
                                         {"key": "field_ks_related_product", "name": "related_product", "label": "Related product",
                                          "type": "post_object", "post_type": ["product"], "return_format": "id"}]}],
            "woocommerce": {"woocommerce_store_address": "500 W Fulton St", "woocommerce_store_city": "Chicago",
                            "woocommerce_default_country": "US:IL", "woocommerce_store_postcode": "60661", "woocommerce_currency": "USD",
                            "woocommerce_calc_taxes": "no", "woocommerce_enable_guest_checkout": "yes",
                            "woocommerce_coming_soon": "no", "woocommerce_store_pages_only": "no"}},
        "site": {"permalink": "/journal/%postname%/", "front": "home", "blog": "journal",
                 "options": {"blogdescription": "Kitchen tools built to last", "timezone_string": "America/Chicago",
                             "woocommerce_permalinks": {"product_base": "product", "category_base": "shop/category", "tag_base": "shop/tag"}}},
        "users": users + customers, "terms": terms, "media": med, "forms": forms, "tables": tables, "posts": pages + posts,
        "products": products, "orders": orders, "venues": venues, "events": events, "redirects": redirects,
        "menus": [{"name": "Main", "location": "menu-1", "items": menu}],
    }
