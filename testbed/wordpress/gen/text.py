"""Small text engine: fills templates with site-specific vocabulary so posts read like a real site's."""
import random
import re

FIRST = ["Amara", "Ben", "Chloe", "Dev", "Elena", "Femi", "Grace", "Hamid", "Ines", "Jonah", "Keiko", "Liam",
         "Maya", "Noor", "Owen", "Priya", "Quinn", "Rosa", "Sam", "Tariq", "Uma", "Victor", "Wren", "Xavier",
         "Yara", "Zane", "Aisha", "Bruno", "Carmen", "Diego", "Esther", "Felix", "Hana", "Isaac", "Joy", "Kofi",
         "Lena", "Marcus", "Nadia", "Oscar", "Paula", "Ravi", "Sofia", "Theo", "Ursula", "Vera", "Will", "Zoe"]
LAST = ["Okafor", "Lindqvist", "Patel", "Moreno", "Brennan", "Nakamura", "Haddad", "Fischer", "Osei", "Campbell",
        "Novak", "Reyes", "Whitfield", "Kowalski", "Mensah", "Duarte", "Hughes", "Sato", "Abara", "Lund",
        "Delaney", "Ferreira", "Gallagher", "Iqbal", "Jensen", "Kaur", "Larsen", "Mbeki", "O'Neill", "Petrov",
        "Quinlan", "Rossi", "Sullivan", "Tanaka", "Varga", "Walsh", "Yilmaz", "Zhou", "Bishop", "Carver"]


class Text:
    def __init__(self, seed, vocab):
        self.r = random.Random(seed)
        self.v = vocab

    def pick(self, xs):
        return self.r.choice(xs)

    def person(self):
        return f"{self.pick(FIRST)} {self.pick(LAST)}"

    def fill(self, s):
        def rep(m):
            key = m.group(1)
            if key == "person":
                return self.person()
            if key == "first":
                return self.pick(FIRST)
            if key == "n":
                return str(self.r.randint(3, 48))
            if key == "big":
                return f"{self.r.randint(2, 95) * 100:,}"
            if key == "pct":
                return str(self.r.randint(8, 64))
            if key == "money":
                return f"${self.r.randint(2, 120) * 500:,}"
            if key == "day":
                return self.pick(["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"])
            if key == "month":
                return self.pick(["January", "February", "March", "April", "May", "June", "July", "August",
                                  "September", "October", "November", "December"])
            vals = self.v.get(key)
            if not vals:
                raise KeyError(key)
            return self.fill(self.pick(vals))
        return re.sub(r"\{(\w+)\}", rep, s)

    def para(self, kind, sentences=(3, 5)):
        bank = self.v["para_" + kind] if ("para_" + kind) in self.v else self.v["para"]
        n = self.r.randint(*sentences)
        chosen = self.r.sample(bank, min(n, len(bank)))
        return " ".join(self.fill(s) for s in chosen)

    def title(self, kind):
        t = self.fill(self.pick(self.v["title_" + kind]))
        return t[0].upper() + t[1:]

    def body(self, kind, paras=(4, 7), extras=True, photos=0):
        """A list of blocks: p, h2, list, quote, img, gallery, embed."""
        blocks = []
        n = self.r.randint(*paras)
        for i in range(n):
            if i and extras and self.r.random() < 0.18 and "subheads" in self.v:
                blocks.append({"t": "h2", "text": self.fill(self.pick(self.v["subheads"]))})
            blocks.append({"t": "p", "text": self.para(kind)})
            if extras and i == 1 and self.r.random() < 0.25 and "quotes" in self.v:
                blocks.append({"t": "quote", "text": self.fill(self.pick(self.v["quotes"])), "cite": self.person()})
            if extras and i == 2 and self.r.random() < 0.2 and "list_items" in self.v:
                blocks.append({"t": "list", "items": [self.fill(x) for x in self.r.sample(self.v["list_items"], 4)]})
            if photos and i in (1, 3) and self.r.random() < 0.5:
                blocks.append({"t": "img", "n": self.r.randrange(photos), "caption": self.r.random() < 0.6})
        return blocks
