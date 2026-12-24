# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
"""Put 10,000 invented documents into the catalogue of a test archive, to measure search and scrolling.
python tools/many.py .fixtures/data/<name>   (the program must have opened its own archive once, and be closed)"""
import glob, json, random, sqlite3, sys, time, unicodedata, re

path = glob.glob(sys.argv[1] + "/archives/*/catalogue.db")[0]
c = sqlite3.connect(path)
random.seed(4)
senders = [f"{a} {b}" for a in ("Tarnbrook", "Heliotrope", "Quillfeather", "Marrowby", "Ostrava", "Pembleton", "Lindenthal", "Sallowfield") for b in ("Water", "Energy", "Stationers", "Insurance", "Clinic", "Bank", "Motors", "Telecom")]
kinds = ["Bill", "Invoice", "Receipt", "Letter", "Payslip", "Bank statement", "Contract", "Tax notice"]
words = "account balance customer meter quarter supply notice payment renewal policy cover excess garden bicycle washing machine warranty service repair total amount due please thank window heating visit appointment school term holiday council street number reference delivery order".split()
plain = lambda s: "".join(ch for ch in unicodedata.normalize("NFD", s.lower()) if not unicodedata.combining(ch))
drawers = [r[0] for r in c.execute("SELECT id FROM drawers")]
start = time.time()
base = c.execute("SELECT coalesce(max(id),0) FROM docs").fetchone()[0]
facts = json.dumps({"checked": ["date"], "tags": [], "reminders": []})
for i in range(1, 10001):
    d = base + i
    s, k = random.choice(senders), random.choice(kinds)
    date = f"{random.randint(2012, 2026)}-{random.randint(1, 12):02}-{random.randint(1, 28):02}"
    tag = random.choice(["home", "car", "garden", "work"])
    name = f"{date} {s} - {k} {i}.pdf"
    c.execute("INSERT INTO docs (id,state,path,ext,source_name,source_kind,sha256,bytes,added,filed,date,sender,kind,amount,currency,drawer,facts,pages,reading) VALUES (?,'filed',?,'pdf',?,'file',?,1000,1,1,?,?,?,?,'GBP',?,?,2,'done')",
              (d, f"Other/{date[:4]}/{name}", name, f"{i:064x}", date, s, k, random.randint(100, 90000), random.choice(drawers), facts))
    c.execute("INSERT INTO tags VALUES (?,?)", (d, tag))
    c.execute("INSERT INTO fts_docs(rowid, body) VALUES (?,?)", (d, plain(f"{s}\n{k}\n\n\n{name}\n{tag}")))
    for n in (0, 1):
        t = " ".join(random.choice(words) for _ in range(220)) + f" ref{i}x{n}"
        c.execute("INSERT INTO pages (doc,n,text) VALUES (?,?,?)", (d, n, t))
        c.execute("INSERT INTO fts_pages(rowid, body) VALUES (?,?)", (d * 100000 + n, plain(t)))
c.commit()
print("10,000 documents, 20,000 pages in", round(time.time() - start), "s")
