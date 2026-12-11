"""Harbour Notes: a personal blog in a small harbour town. Core only, block theme."""
from common import *
from text import Text

V = {
    "place": ["the north quay", "Gull Point", "the old ferry slip", "Saltmarsh Lane", "the breakwater", "Kettle Cove",
              "the fish market", "the lighthouse path", "Ropewalk Hill", "the boatyard"],
    "boat": ["Tern", "the dinghy", "our little sloop", "the club's Wayfarer", "a borrowed kayak"],
    "dish": ["mussels with cider and leeks", "smoked mackerel pâté", "a slow bean stew", "rhubarb crumble",
             "crab on toast", "brown bread with treacle", "chowder", "pickled samphire", "lemon and thyme hake"],
    "weather": ["a grey easterly", "flat calm", "a sharp sea mist", "the first proper sun in weeks",
                "squalls coming in off the bay", "a soft westerly"],
    "title_post": ["Notes from {place}", "{weather} and {dish}", "A morning on {boat}", "What I cooked this week: {dish}",
                   "Walking to {place} before breakfast", "The tide tables, and other small obsessions",
                   "Fixing {boat}, again", "Ten minutes at {place}", "On learning to read the water",
                   "{month} in the harbour", "Recipe: {dish}", "Things I noticed at {place}", "Light at {place}",
                   "A slow weekend with {dish}", "Why I keep a logbook"],
    "para": ["We went down to {place} early, when the only sound was the halyards knocking.",
             "The forecast promised {weather}, and for once it was right.",
             "I have been making {dish} on Sundays since we moved here, and it keeps changing.",
             "{first} from the boatyard says the trick is patience, which is not my strong point.",
             "By the time we got back the tide had turned and {place} was half underwater.",
             "There is a particular blue that only shows up here in {month}, and I have never managed to photograph it.",
             "I spent most of the afternoon sanding the rudder on {boat} and listening to the radio.",
             "The fishmonger had {n} kinds of fish on the slab, which is a lot for a Tuesday.",
             "We took {boat} out past the breakwater for the first time this year.",
             "My notebook is mostly tide times, shopping lists and half-remembered bird names.",
             "If you visit, go to {place} at low water and walk out as far as the weed line.",
             "The recipe is forgiving: use whatever the market has, and don't rush the onions.",
             "A neighbour left a bag of windfall apples on the step, so the week's plans changed.",
             "I keep meaning to write about the harbour master, who has opinions about everything.",
             "Nothing much happened, which is exactly why I like it here.",
             "The light came in sideways around four o'clock and everything turned gold for about ten minutes."],
    "subheads": ["What you'll need", "Getting there", "The short version", "A note on timing", "Afterwards"],
    "quotes": ["The sea doesn't care how busy you are.", "Leave it better than you found it.",
               "Always check the tide before you check the weather."],
    "list_items": ["A warm hat, even in {month}", "The tide tables for the week", "{dish}", "A flask of tea",
                   "Spare line and a knife", "Waterproof notebook", "Binoculars", "Sun cream, optimistically"],
    "comments": ["This made me want to visit {place}. Is there parking nearby?", "I made the {dish} last night. Lovely!",
                 "We sailed past there in {month} and it was just as you describe.",
                 "Beautiful writing as always.", "How long did the repair take in the end?",
                 "Could you share where you get your tide tables?", "Same weather here, {weather} all week."],
    "replies": ["Thank you! There's a small car park by {place}.", "So glad it worked. Add more lemon next time.",
                "About {n} hours, spread over three weekends.", "Thanks for reading, {first}."],
}


def build():
    tx = Text(1, V)
    r = tx.r
    dom = "harbour-notes.example.org"
    me = {"login": "maren", "email": f"maren@{dom}", "first": "Maren", "last": "Holt", "role": "administrator",
          "bio": "I write about boats, food and the small harbour town I moved to in 2021.", "password": "modern",
          "registered": "2021-05-02 10:00:00"}
    partner = {"login": "tobias", "email": f"tobias@{dom}", "first": "Tobias", "last": "Holt", "role": "author",
               "bio": "Occasional guest posts about woodwork and engines.", "password": "phpass",
               "registered": "2022-01-15 18:30:00"}
    dates = spread(r, 60, "2023-01-10", "2026-12-01")
    subjects = ["harbour at dawn", "boats on moorings", "mussels in a pot", "lighthouse path", "rope on the quay",
                "fishing boat unloading", "sea mist over the bay", "bread on a board", "sanding the rudder",
                "tide coming in", "gulls on the harbour wall", "kitchen window", "low water at the cove",
                "dinghy on the slipway", "market stall", "sunset over the breakwater"]
    med = media(r, 32, 0, subjects, dates, author="maren", alt_rate=0.6)
    cats = ["sailing", "kitchen", "walks", "photography", "notes"]
    terms = [{"tax": "category", "slug": c, "name": c.capitalize()} for c in cats]
    tags = ["tides", "recipes", "boat-repair", "winter", "summer", "birds", "markets", "logbook", "light"]
    terms += [{"tax": "post_tag", "slug": t, "name": t.replace("-", " ")} for t in tags]
    posts = []
    for i, d in enumerate(dates):
        blocks = tx.body("post", paras=(3, 6), photos=len(med))
        if i % 9 == 4:
            blocks.insert(2, {"t": "gallery", "ns": r.sample(range(len(med)), 3)})
        if i % 17 == 8:
            blocks.insert(1, {"t": "embed", "vid": r.choice(YOUTUBE)})
        status = "publish"
        if i == len(dates) - 1:
            status = "draft"
        p = {"key": f"post{i}", "type": "post", "title": tx.title("post"), "date": fmt(d), "status": status,
             "author": "tobias" if i % 7 == 3 else "maren", "content": render(blocks, media_list=med),
             "terms": {"category": [r.choice(cats)], "post_tag": r.sample(tags, r.randint(0, 3))},
             "comments": comments(tx, d, r.choice([0, 0, 1, 2, 3, 5]), [me], statuses=[("1", 9), ("0", 1)])}
        if r.random() < 0.8:
            p["featured"] = r.randrange(len(med))
        if i in (12, 40):
            p["excerpt"] = tx.para("post", (1, 1))
        if i == 30:
            p["sticky"] = True
        if i == 25:
            p["revisions"] = [render(blocks[:2])]
        posts.append(p)
    about = [{"t": "img", "n": 0, "caption": False},
             {"t": "p", "text": "I'm Maren. I moved to the harbour in 2021 with a half-finished boat and no plan."},
             {"t": "p", "text": "This is where I write about sailing, cooking with what the market has, and walking the coast path."},
             {"t": "p", "text": 'If you want to say hello, the <a href="%%LINK:contact%%">contact page</a> has my email.'}]
    pages = [
        {"key": "about", "type": "page", "title": "About", "slug": "about", "date": "2023-01-05 10:00:00",
         "content": render(about, media_list=med)},
        {"key": "contact", "type": "page", "title": "Contact", "slug": "contact", "date": "2023-01-05 10:05:00",
         "content": render([{"t": "p", "text": "Email me at maren@harbour-notes.example.org. I read everything, slowly."}])},
        {"key": "now", "type": "page", "title": "Now", "slug": "now", "date": "2025-02-01 09:00:00",
         "content": render([{"t": "p", "text": "What I'm doing now:"},
                            {"t": "list", "items": ["Re-rigging the sloop", "Learning to bake rye", "Walking the whole coast path in stages"]}])},
        {"key": "logbook", "type": "page", "title": "Logbook", "slug": "logbook", "parent": "now",
         "date": "2025-02-02 09:00:00", "content": render([{"t": "p", "text": "A running list of every trip out this year."}])},
    ]
    return {
        "site": {"permalink": "/%postname%/", "options": {"blogdescription": "Boats, food and a small harbour town",
                                                          "posts_per_page": 10, "default_comment_status": "open"}},
        "users": [me, partner], "terms": terms, "media": med, "posts": pages + posts,
        "navigation": [{"name": "Header navigation", "items": [{"title": "About", "post": "about"},
                                                               {"title": "Now", "post": "now"},
                                                               {"title": "Contact", "post": "contact"}]}],
    }
