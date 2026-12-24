# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
"""Makes the invented papers: the sample archive that ships, and test fixtures in .fixtures.
Every company, person, number and address is made up. Run: python tools/papers.py, or with --tests to leave the sample archive as it is."""
import io, json, math, os, random, sys
from reportlab.pdfgen import canvas
from reportlab.lib.pagesizes import A4
from reportlab.lib.colors import HexColor
from PIL import Image, ImageDraw, ImageFilter, ImageFont
import pymupdf

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "src-tauri", "resources", "sample")
FIX = os.path.join(ROOT, ".fixtures", "papers")
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
F = os.path.join(ROOT, "src-tauri", "resources", "fonts")
pdfmetrics.registerFont(TTFont("Mu", os.path.join(F, "Mulish-Regular.ttf")))
pdfmetrics.registerFont(TTFont("MuB", os.path.join(F, "Mulish-Bold.ttf")))
pdfmetrics.registerFont(TTFont("Co", os.path.join(F, "CourierPrime-Regular.ttf")))
ME = ["Rosalind Achterberg", "14 Larkspur Lane", "Fernbridge FB2 7QT"]
random.seed(17)

def letter(head, colour, lines, table=None, foot="", big=None, me=ME, style="bar", pages=1, body_font="Mu", extra=None):
    b = io.BytesIO(); c = canvas.Canvas(b, pagesize=A4, invariant=1); c.setAuthor("Invented sample"); w, h = A4
    for p in range(pages):
        col = HexColor(colour)
        if style == "bar":
            c.setFillColor(col); c.rect(0, h-26, w, 26, 0, 1); c.setFont("MuB", 21); c.drawString(56, h-72, head[0])
        elif style == "block":
            c.setFillColor(col); c.roundRect(56, h-104, 46, 46, 8, 0, 1); c.setFont("MuB", 18); c.drawString(114, h-80, head[0])
        elif style == "centre":
            c.setFillColor(col); c.setFont("MuB", 19); c.drawCentredString(w/2, h-64, head[0]); c.setStrokeColor(col); c.line(56, h-78, w-56, h-78)
        elif style == "right":
            c.setFillColor(col); c.setFont("MuB", 20); c.drawRightString(w-56, h-68, head[0]); c.rect(56, h-82, w-112, 2, 0, 1)
        c.setFillColor(HexColor("#444444")); c.setFont("Mu", 8)
        for i, t in enumerate(head[1:]):
            (c.drawCentredString(w/2, h-92-i*11, t) if style == "centre" else c.drawRightString(w-56, h-100-i*11, t))
        c.setFillColor(HexColor("#1c1c1c")); y = h-150
        if p == 0:
            c.setFont(body_font, 10.5)
            for t in me: c.drawString(56, y, t); y -= 14
            y -= 26
        body = lines if pages == 1 else lines[p]
        for t in body:
            if t.startswith("# "): c.setFont("MuB", 14); c.drawString(56, y, t[2:]); y -= 24; continue
            if t.startswith("* "): c.setFont("MuB", 10.5); c.drawString(56, y, t[2:]); y -= 16; continue
            c.setFont(body_font, 10.5)
            if "\t" in t:
                a, d = t.split("\t"); c.drawString(56, y, a); c.drawRightString(w-56, y, d); y -= 16; continue
            c.drawString(56, y, t); y -= 15.5
        if table and p == 0:
            y -= 8; c.setFont("MuB", 9.5); cols = table[0]; xs = [56, 112, 330, 405, 470] if len(cols) == 5 else [56 + i*(w-112)/len(cols) for i in range(len(cols))]
            for x, t in zip(xs, cols): c.drawString(x, y, t)
            y -= 6; c.setStrokeColor(HexColor("#999999")); c.line(56, y, w-56, y); y -= 14; c.setFont("Mu", 9.5)
            for r in table[1:]:
                for x, t in zip(xs, r): c.drawString(x, y, t)
                y -= 15
            c.line(56, y+6, w-56, y+6); y -= 12
        if big and p == 0:
            c.setFont("MuB", 13); c.drawString(56, y, big[0]); c.drawRightString(w-56, y, big[1]); y -= 22
        for t in (extra or []) if p == 0 else []:
            c.setFont(body_font, 10.5); c.drawString(56, y, t); y -= 15.5
        c.setFont("Mu", 7.5); c.setFillColor(HexColor("#666666")); c.drawCentredString(w/2, 40, foot)
        c.showPage()
    c.save(); return b.getvalue()

def raster(pdf, dpi=200, n=0):
    p = pymupdf.open(stream=pdf, filetype="pdf")[n].get_pixmap(dpi=dpi); return Image.frombytes("RGB", (p.width, p.height), p.samples)

def scan(im, angle=0.0, noise=5, tint=(250, 248, 243), turn=0, blur=0.5, grey=False):
    """Paper as a cheap scanner sees it."""
    im = im.convert("RGB")
    bg = Image.new("RGB", im.size, (255, 255, 255))
    im = im.rotate(-angle, resample=Image.BICUBIC, fillcolor=(255, 255, 255))
    from PIL import ImageChops
    im = ImageChops.multiply(im, Image.new("RGB", im.size, tint))
    n = Image.effect_noise(im.size, noise*3).convert("L"); n = n.point(lambda v: 255-abs(v-128)//3)
    im = ImageChops.multiply(im, Image.merge("RGB", (n, n, n))).filter(ImageFilter.GaussianBlur(blur))
    if grey: im = im.convert("L").convert("RGB")
    if turn: im = im.rotate(turn, expand=True)
    return im

def blank(size=(1654, 2339), specks=6):
    im = Image.new("RGB", size, "white"); d = ImageDraw.Draw(im)
    for _ in range(specks): x, y = random.randint(40, size[0]-40), random.randint(40, size[1]-40); d.ellipse([x, y, x+3, y+3], fill=(150, 150, 150))
    return scan(im, 0, 4)

def pdf_of(images, dpi=200, q=72):
    b = io.BytesIO(); c = canvas.Canvas(b, invariant=1)
    from reportlab.lib.utils import ImageReader
    for im in images:
        j = io.BytesIO(); im.save(j, "JPEG", quality=q); w, h = im.size[0]*72/dpi, im.size[1]*72/dpi
        c.setPageSize((w, h)); c.drawImage(ImageReader(j), 0, 0, w, h); c.showPage()
    c.save(); return b.getvalue()

def receipt(shop, address, date, items, total, extra):
    f = ImageFont.truetype(os.path.join(F, "CourierPrime-Regular.ttf"), 34); fb = ImageFont.truetype(os.path.join(F, "Mulish-Bold.ttf"), 52)
    h = 620 + 46*len(items) + 46*len(extra); im = Image.new("RGB", (820, h), "white"); d = ImageDraw.Draw(im)
    y = 60; d.text((410, y), shop, font=fb, fill=(25, 25, 25), anchor="mt"); y += 80
    for a in address: d.text((410, y), a, font=f, fill=(40, 40, 40), anchor="mt"); y += 42
    y += 24; d.text((60, y), date, font=f, fill=(40, 40, 40)); y += 66
    for a, b in items: d.text((60, y), a, font=f, fill=(35, 35, 35)); d.text((760, y), b, font=f, fill=(35, 35, 35), anchor="rt"); y += 46
    y += 12; d.line([60, y, 760, y], fill=(60, 60, 60), width=3); y += 22
    d.text((60, y), "TOTAL", font=f, fill=(20, 20, 20)); d.text((760, y), total, font=f, fill=(20, 20, 20), anchor="rt"); y += 70
    for a in extra: d.text((410, y), a, font=f, fill=(50, 50, 50), anchor="mt"); y += 46
    return im

papers, files = [], {}
def add(name, data, drawer=None, days_ago=0, remind=(), **slip):
    files[name] = data
    e = {"file": name, "days_ago": days_ago, "remind": [list(r) for r in remind], "slip": slip}
    if drawer: e["drawer"] = drawer
    papers.append(e)

gbp = lambda m: {"minor": m, "currency": "GBP"}

def filed():
    months = [("2026-01", "14 January 2026", 6420), ("2026-04", "14 April 2026", 7115), ("2026-07", "14 July 2026", 4388), ("2026-10", "14 October 2026", 5872)]
    for i, (ym, d, amt) in enumerate(months):
        t = f"£{amt/100:.2f}"
        add(f"tarnbrook-{ym}.pdf", letter(["Tarnbrook Water", "Reservoir House, Fernbridge FB1 1AA", "www.tarnbrookwater.example", "Customer number 4471 0932"], "#1f6f8b",
            ["# Your water bill", f"Bill date\t{d}", "Customer number\t4471 0932", "Meter serial\tTW-88120", "", "This bill covers your water supply and waste water for the last quarter."],
            [["Charge", "Used", "Rate", "Amount"], ["Fresh water", f"{18+i*3} m³", "£1.92", f"£{amt*0.6/100:.2f}"], ["Waste water", f"{17+i*3} m³", "£1.36", f"£{amt*0.4/100:.2f}"]],
            "Tarnbrook Water is an invented company. This is a sample document.", ("Total to pay", t), extra=["We will collect this by Direct Debit. You do not need to do anything."]),
            "Household", 345-i*90, date=ym+"-14", sender="Tarnbrook Water", kind="Bill", amount=gbp(amt), tags=["water"])
    for ym, d, amt in [("2026-03", "02 March 2026", 13890), ("2026-06", "02 June 2026", 9410), ("2026-09", "02 September 2026", 8875)]:
        add(f"heliotrope-energy-{ym}.pdf", letter(["Heliotrope Energy", "Sunward Park, Millcote MC4 2LP", "heliotrope-energy.example"], "#c2571a",
            ["# Electricity statement", f"Statement date\t{d}", "Account number\tHE-2290-771", "", "Here is what you used and what it cost."],
            [["Period", "Units", "Price per unit", "Cost"], ["Day", "412 kWh", "24.1p", "£99.29"], ["Night", "188 kWh", "13.4p", "£25.19"]], "Heliotrope Energy is an invented company.", ("Amount due", f"£{amt/100:.2f}"), style="block"),
            "Household", 290 if ym == "2026-03" else 200 if ym == "2026-06" else 108, date=ym+"-02", sender="Heliotrope Energy", kind="Bill", amount=gbp(amt), tags=["electricity"])
    add("home-policy.pdf", letter(["Hollis & Wren Mutual", "Insurance since 1911", "27 Exchange Row, Millcote MC1 9DD"], "#23395b",
        [["# Home insurance policy", "Policy number\tHWM-55-203981", "Start of cover\t8 February 2026", "Buildings\t£420,000", "Contents\t£65,000", "", "Thank you for insuring your home with us. This schedule and the policy booklet", "together form your contract. Please keep them in a safe place.", "", "* What is covered", "Fire, flood, storm, theft and escape of water, with an excess of £250.", "Bicycles away from home up to £1,200 each.", "", "* Your premium", "Yearly premium including tax\t£318.40"],
         ["# How to make a claim", "Call us within 30 days. Have your policy number ready.", "Take photographs of the damage before anything is repaired.", "Keep receipts for emergency repairs, such as a plumber or a locksmith.", "", "* What we will ask for", "A list of damaged items with their age and price", "Receipts, bank statements or photographs", "A crime number, if something was stolen"]],
        foot="Hollis & Wren Mutual is an invented insurer.", style="right", pages=2),
        "Insurance", 320, [("renewal", 41, 30)], date="2026-02-08", sender="Hollis & Wren Mutual", kind="Insurance policy", amount=gbp(31840), title="Home insurance", tags=["home"])
    add("home-policy-2025.pdf", letter(["Hollis & Wren Mutual", "Insurance since 1911", "27 Exchange Row, Millcote MC1 9DD"], "#23395b",
        ["# Home insurance policy", "Policy number\tHWM-55-187340", "Date of issue\t9 February 2025", "Buildings\t£405,000", "Contents\t£65,000", "", "* Your premium", "Yearly premium including tax\t£274.90"], foot="Hollis & Wren Mutual is an invented insurer.", style="right"),
        "Insurance", 683, date="2025-02-09", sender="Hollis & Wren Mutual", kind="Insurance policy", amount=gbp(27490), title="Home insurance", tags=["home"])
    add("broadband.pdf", letter(["Skylark Broadband", "Aerial House, Millcote MC3 5SB", "skylark-broadband.example"], "#5a3f8f",
        ["# Your broadband contract", "Contract number\tSKY-7741-2290", "Contract start\t20 February 2025", "Minimum term\t24 months", "Speed\t150 Mbit/s", "", "* How to end it", "You can end the contract after the minimum term with 30 days' notice in writing.", "Without notice it renews automatically for another 12 months at the price then", "in force."], None, "Skylark Broadband is an invented company.", ("Price per month", "£31.50"), style="block"),
        "Household", 672, date="2025-02-20", sender="Skylark Broadband", kind="Contract", amount=gbp(3150), title="Broadband contract", tags=["internet"])
    add("car-policy.pdf", letter(["Hollis & Wren Mutual", "Insurance since 1911", "27 Exchange Row, Millcote MC1 9DD"], "#23395b",
        ["# Motor insurance certificate", "Certificate number\tHWM-71-118204", "Date of issue\t19 May 2026", "Vehicle\tCorvane Pico, FB19 XWZ", "Cover\tComprehensive", "Premium\t£412.75", "", "This certificate shows that the vehicle above is insured as the law requires."], foot="Hollis & Wren Mutual is an invented insurer.", style="right"),
        "Insurance", 219, [("renewal", 146, 30)], date="2026-05-19", sender="Hollis & Wren Mutual", kind="Insurance policy", amount=gbp(41275), title="Motor insurance", tags=["car"])
    for m, d in [("08", "31 August 2026"), ("09", "30 September 2026"), ("10", "31 October 2026"), ("11", "30 November 2026")]:
        add(f"payslip-2026-{m}.pdf", letter(["Pemberley Joinery Ltd", "Unit 6, Sawmill Yard, Fernbridge FB3 5TR"], "#4a5d23",
            ["# Payslip", f"Pay date\t{d}", "Employee number\t0317", "Tax code\t1257L"], [["Item", "Rate", "Hours", "Amount"], ["Basic pay", "£19.20", "160", "£3,072.00"], ["Tax", "", "", "-£404.80"], ["National Insurance", "", "", "-£161.92"], ["Pension", "", "", "-£153.60"]], "Pemberley Joinery Ltd is an invented company.", ("Net pay", "£2,351.68"), style="centre"),
            "Work", 115-30*(int(m)-8), date=f"2026-{m}-{'30' if m in ('09','11') else '31'}", sender="Pemberley Joinery Ltd", kind="Payslip", amount=gbp(235168), tags=["salary"])
    add("tax-notice.pdf", letter(["Office of Revenue", "Self Assessment, PO Box 400, Kingsmere KM1 0RV"], "#2b2b2b",
        ["# Tax calculation for the year 2025 to 2026", "Date\t21 August 2026", "Taxpayer reference\t61204 88731", "", "We have worked out your tax from the return you sent us."], [["Income", "Amount"], ["Pay from employment", "£36,864.00"], ["Letting a room", "£2,150.00"], ["Tax already paid", "£4,857.60"]], "The Office of Revenue is an invented authority.", ("Tax to pay", "£430.00"), style="centre", extra=["Please pay by 31 January 2027."]),
        "Tax", 120, [("payment", 38, 14)], date="2026-08-21", sender="Office of Revenue", kind="Tax notice", amount=gbp(43000), title="Tax calculation 2025 to 2026", tags=["tax 2026"])
    add("dentist.pdf", letter(["Fernbridge Dental Practice", "3 Market Cross, Fernbridge FB1 4HN"], "#2f7f79", ["# Treatment estimate", "Date\t11 June 2026", "Patient\tRosalind Achterberg", "", "Dear Rosalind Achterberg,", "after your check-up we suggest replacing the crown on the lower left molar.", "The treatment takes two appointments, about ten days apart."], [["Treatment", "Price"], ["Porcelain crown", "£545.00"], ["X-ray", "£24.00"]], "Fernbridge Dental Practice is invented.", ("Total", "£569.00"), style="block"),
        "Health", 196, date="2026-06-11", sender="Fernbridge Dental Practice", kind="Medical letter", amount=gbp(56900), title="Estimate for a crown", tags=["teeth"])
    add("washing-machine.pdf", letter(["Brightwell Appliances", "Orders and guarantees, Dock 9, Millcote MC7 7BX"], "#6b2d5c", ["# Guarantee certificate", "Purchase date\t27 March 2025", "Product\tAquila 814 washing machine", "Serial number\tAQ814-0093-5521", "Guarantee\t2 years, parts and labour", "", "Keep this certificate with your receipt. You need both for a repair."], None, "Brightwell Appliances is an invented shop.", ("Price paid", "£489.00"), style="bar"),
        "Warranties", 400, [("warranty", 93, 30)], date="2025-03-27", sender="Brightwell Appliances", kind="Warranty", amount=gbp(48900), title="Aquila washing machine", tags=["kitchen"])
    def statement(name, day, iso, ago, opening, moves):
        left, rows = opening, [["Date", "Details", "Out", "In", "Balance"], ["", "Opening balance", "", "", f"£{opening/100:,.2f}"]]
        for d, t, m in moves:
            left += m
            rows.append([d, t, f"£{-m/100:,.2f}" if m < 0 else "", f"£{m/100:,.2f}" if m > 0 else "", f"£{left/100:,.2f}"])
        add(name, letter(["Kingsmere Savings Bank", "Fernbridge branch, sort code 00-00-00"], "#1d4d3a", ["# Account statement", f"Statement date\t{day}", "Account number\t00128841"], rows, "Kingsmere Savings Bank is an invented bank.", ("Closing balance", f"£{left/100:,.2f}"), style="right"),
            "Money", ago, date=iso, sender="Kingsmere Savings Bank", kind="Bank statement", tags=[])
        return left
    left = statement("bank-statement-07.pdf", "31 July 2026", "2026-07-31", 144, 212655, [("02 Jul", "SKYLARK BROADBAND", -3150), ("15 Jul", "FERNBRIDGE GROCERS", -6233), ("31 Jul", "PEMBERLEY JOINERY", 235168)])
    left = statement("bank-statement-08.pdf", "31 August 2026", "2026-08-31", 113, left, [("03 Aug", "SKYLARK BROADBAND", -3150), ("05 Aug", "TARNBROOK WATER", -4388), ("14 Aug", "FERNBRIDGE GROCERS", -7125), ("31 Aug", "PEMBERLEY JOINERY", 235168)])
    left = statement("bank-statement-09.pdf", "30 September 2026", "2026-09-30", 83, left, [("02 Sep", "SKYLARK BROADBAND", -3150), ("11 Sep", "FERNBRIDGE GROCERS", -5890), ("21 Sep", "CASH MACHINE HIGH ST", -10000), ("30 Sep", "PEMBERLEY JOINERY", 235168)])
    statement("bank-statement.pdf", "30 November 2026", "2026-11-30", 22, 389210, [("02 Nov", "SKYLARK BROADBAND", -3150), ("03 Nov", "TARNBROOK WATER", -5872), ("03 Nov", "QUILLFEATHER GYM", -2900), ("07 Nov", "HELIOTROPE ENERGY", -8875), ("09 Nov", "RAVELIN GARAGE", -26404), ("12 Nov", "FERNBRIDGE GROCERS", -6418), ("17 Nov", "QUILLFEATHER GYM", -2900), ("28 Nov", "PEMBERLEY JOINERY", 235168)])
    add("school.pdf", letter(["Fernbridge Primary School", "Chapel Hill, Fernbridge FB2 1SC"], "#8a4b08", ["# Spring term dates", "9 December 2026", "", "Dear parents and carers,", "the spring term starts on 6 January 2027. Half term is from 15 to 19 February.", "Please return the trip form for the canal museum by 15 January 2027.", "", "Kind regards,", "Tobias Merriweather, head teacher"], foot="Fernbridge Primary School is invented.", style="centre"),
        "Family", 12, [("reply", 22, 3)], date="2026-12-09", sender="Fernbridge Primary School", kind="Letter", title="Spring term dates", tags=["school"])
    add("garage.pdf", letter(["Ravelin Garage", "Station Approach, Fernbridge FB1 6RG", "VAT 000 1234 56"], "#7a1f1f", ["# Invoice 2026-0418", "Invoice date\t5 October 2026", "Vehicle\tCorvane Pico, FB19 XWZ", "Mileage\t41,208"], [["Work", "Hours", "Price"], ["Yearly service", "1.5", "£96.00"], ["Front brake pads", "0.8", "£74.50"], ["Oil and filter", "", "£41.20"], ["VAT 20%", "", "£42.34"]], "Ravelin Garage is an invented garage.", ("Invoice total", "£254.04"), style="bar"),
        "Car", 80, [("service", 9, 14)], date="2026-10-05", sender="Ravelin Garage", kind="Invoice", amount=gbp(25404), title="Yearly service and brake pads", tags=["car"])
    add("rent-guarantee.pdf", letter(["Rosalind Achterberg", "14 Larkspur Lane, Fernbridge FB2 7QT"], "#333333", ["# Lodger agreement", "Date\t1 September 2026", "", "Between Rosalind Achterberg and Ignatius Bellweather for the back room at", "14 Larkspur Lane, from 1 September 2026 for twelve months.", "", "Rent per month\t£430.00", "Deposit\t£430.00", "Notice\tone month, in writing"], me=["Ignatius Bellweather", "14 Larkspur Lane", "Fernbridge FB2 7QT"], foot="An invented agreement.", style="centre"),
        "Household", 112, [("expiry", 251, 45)], date="2026-09-01", sender="Ignatius Bellweather", kind="Contract", amount=gbp(43000), title="Lodger agreement", tags=["back room"])

def waiting():
    bill = letter(["Tarnbrook Water", "Reservoir House, Fernbridge FB1 1AA", "www.tarnbrookwater.example", "Customer number 4471 0932"], "#1f6f8b",
        ["# Your water bill", "Bill date\t14 December 2026", "Customer number\t4471 0932", "Meter serial\tTW-88120", "", "This bill covers your water supply and waste water for the last quarter."],
        [["Charge", "Used", "Rate", "Amount"], ["Fresh water", "21 m³", "£1.92", "£40.32"], ["Waste water", "20 m³", "£1.36", "£27.20"]], "Tarnbrook Water is an invented company. This is a sample document.", ("Total to pay", "£67.52"), extra=["Please pay by 11 January 2027."])
    add("Scan 0001.pdf", pdf_of([scan(raster(bill), 2.3), blank()]))
    add("photo receipt.jpg", scan(receipt("Fernbridge Grocers", ["12 High Street", "Fernbridge FB1 2GR"], "19/12/2026  17:42", [("Bread, seeded", "2.35"), ("Milk 2 l", "1.75"), ("Pears 1.2 kg", "3.12"), ("Coffee beans", "7.90"), ("Washing powder", "8.49")], "£23.61", ["CARD ENDING 0000", "Thank you", "fernbridgegrocers.example"]), -1.6, 7, (246, 244, 236)))
    add("Kaufvertrag Fahrrad.pdf", letter(["Radhaus Lindenthal", "Uferstraße 8, 50000 Musterstadt", "radhaus-lindenthal.example"], "#205072", ["# Rechnung", "Rechnungsdatum\t3. Dezember 2026", "Rechnungsnummer\tRL-2026-1187", "", "Vielen Dank für Ihren Einkauf. Auf den Rahmen geben wir fünf Jahre Garantie."], [["Artikel", "Menge", "Preis"], ["Trekkingrad Möwe 28 Zoll", "1", "1.149,00 €"], ["Fahrradschloss", "1", "39,90 €"]], "Radhaus Lindenthal ist ein erfundenes Geschäft.", ("Gesamtbetrag", "1.188,90 €"), extra=["Zahlbar bis 17. Dezember 2026 ohne Abzug."], style="block"))
    clinic = letter(["Millcote General Hospital", "Eye clinic, Park Road, Millcote MC2 8EY"], "#30588c", ["# Your appointment", "17 December 2026", "", "Dear Rosalind Achterberg,", "we have booked an appointment for you at the eye clinic.", "", "Date\t26 January 2027 at 10:40", "Room\tC 14, second floor", "", "Please bring your glasses and a list of your medicines.", "You must not drive home after the drops, so ask someone to collect you.", "", "If you cannot come, tell us by 19 January 2027."], foot="Millcote General Hospital is invented.", style="right")
    add("IMG_2207.jpg", scan(raster(clinic, 180), 0.6, 5, (244, 241, 235), 90))
    add("bibliotheque.pdf", letter(["Médiathèque de Valbrume", "2 place des Tilleuls, 00000 Valbrume"], "#5b3a8c", ["# Abonnement annuel", "Le 10 décembre 2026", "", "Madame,", "votre abonnement arrive à échéance le 31 janvier 2027.", "Pour le renouveler, il suffit de nous renvoyer ce coupon avec votre règlement."], None, "La médiathèque de Valbrume est inventée.", ("Montant à régler", "24,00 €"), style="centre"))
    a = letter(["Ravelin Garage", "Station Approach, Fernbridge FB1 6RG"], "#7a1f1f", ["# Reminder: yearly inspection", "Date\t15 December 2026", "Vehicle\tCorvane Pico, FB19 XWZ", "", "The yearly inspection of your car is due before 28 January 2027.", "Call us to book a slot. It takes about an hour."], foot="Ravelin Garage is an invented garage.", style="bar")
    add("garage reminder.pdf", a)

def main():
    for d in (OUT, FIX): os.makedirs(d, exist_ok=True)
    filed(); waiting()
    if "--tests" in sys.argv: return fixtures()
    keep = os.path.join(OUT, ".keep")
    if os.path.exists(keep): os.remove(keep)
    for n, d in files.items():
        p = os.path.join(OUT, n)
        if isinstance(d, Image.Image): d.save(p, "JPEG", quality=78)
        else: open(p, "wb").write(d)
    json.dump({"papers": papers,
        "searches": [["Water bills", "from:\"Tarnbrook Water\""], ["Paid over £100", "over:100"], ["Everything about the car", "corvane"]],
        "rules": [["text", "fernbridgegrocers.example", "sender", "Fernbridge Grocers"], ["sender", "Tarnbrook Water", "kind", "Bill"], ["sender", "Heliotrope Energy", "drawer", "Household"], ["sender", "Ravelin Garage", "drawer", "Car"], ["sender", "Hollis & Wren Mutual", "drawer", "Insurance"], ["sender", "Pemberley Joinery Ltd", "drawer", "Work"], ["sender", "Tarnbrook Water", "drawer", "Household"], ["sender", "Tarnbrook Water", "tag", "water"]],
        "bundle": ["Tax year 2026", "Tax", "payslip", ["payslip-2026-08.pdf", "payslip-2026-09.pdf", "payslip-2026-10.pdf", "payslip-2026-11.pdf", "tax-notice.pdf", "rent-guarantee.pdf"]]},
        open(os.path.join(OUT, "papers.json"), "w", encoding="utf8"), ensure_ascii=False, indent=1)
    fixtures()
    print(len(files), "papers,", sum(os.path.getsize(os.path.join(OUT, f)) for f in os.listdir(OUT))//1024, "KB")

def separator():
    import qrcode
    raise SystemExit

def fixtures():
    w = lambda n, d: open(os.path.join(FIX, n), "wb").write(d)
    L = lambda who, date, total, words, lang=None: letter([who, "Any Street 1"], "#333333", ["# " + words[0], date] + words[1:], None, "Invented", total and ("Total" if not lang else lang, total))
    langs = {
        "deu": L("Stadtwerke Musterstadt", "Rechnungsdatum 12. März 2026", "84,30 €", ["Jahresabrechnung Strom", "Sehr geehrte Frau Achterberg, für Ihre Wohnung in der Königstraße", "berechnen wir den Verbrauch über das vergangene Jahr."], "Gesamtbetrag"),
        "fra": L("Électricité de Valbrume", "Le 5 février 2026", "61,75 €", ["Facture d'électricité", "Chère cliente, veuillez trouver ci-joint votre facture détaillée", "pour la période écoulée. Merci de votre fidélité."], "Montant à payer"),
        "spa": L("Aguas de Miralmonte", "Fecha: 9 de mayo de 2026", "37,20 €", ["Factura del agua", "Estimada señora, adjuntamos la factura correspondiente al último", "trimestre. El próximo año cambiará la dirección de la oficina."], "Total a pagar"),
        "ita": L("Comune di Valserena", "Data 18 giugno 2026", "112,00 €", ["Avviso di pagamento", "Gentile signora, la informiamo che la tassa sui rifiuti è dovuta", "entro la fine del mese. Può pagare anche presso la posta."], "Totale da pagare"),
        "nld": L("Waterbedrijf Lissewaard", "Datum 21 augustus 2026", "45,60 €", ["Jaarrekening water", "Geachte mevrouw, hierbij ontvangt u de rekening voor het verbruik", "van uw woning. Wij schrijven het bedrag automatisch af."], "Totaalbedrag"),
        "por": L("Águas de Vilamar", "Data 3 de outubro de 2026", "29,90 €", ["Fatura da água", "Estimada cliente, enviamos a fatura referente ao consumo do último", "período. A próxima leitura será feita em novembro. Não é necessário responder."], "Total a pagar"),
        "pol": L("Wodociągi Jasnogóra", "Data wystawienia 14 listopada 2026", "152,40 zł", ["Faktura za wodę", "Szanowna Pani, przesyłamy fakturę za zużycie wody w ostatnim kwartale.", "Prosimy o zapłatę w ciągu czternastu dni. Dziękujemy."], "Razem do zapłaty"),
    }
    for k, d in langs.items(): w(f"scan-{k}.pdf", pdf_of([scan(raster(d), random.choice([-1.8, 1.2, 0.7]))]))
    en = files["garage.pdf"]
    im = raster(en)
    w("upside-down.pdf", pdf_of([scan(im, 1.0, turn=180)])); w("sideways.pdf", pdf_of([scan(im, 0.5, turn=270)]))
    w("skew-minus-6.pdf", pdf_of([scan(im, -6.0)])); w("three-pages-blank-middle.pdf", pdf_of([scan(im, 0.8), blank(), scan(raster(files["dentist.pdf"]), -1.1)]))
    b = [scan(im), scan(raster(files["dentist.pdf"]))]; b[0].save(os.path.join(FIX, "two-pages.tif"), save_all=True, append_images=[b[1]], compression="jpeg", dpi=(200, 200))
    d = pymupdf.open(stream=files["school.pdf"], filetype="pdf"); d.save(os.path.join(FIX, "protected.pdf"), encryption=pymupdf.PDF_ENCRYPT_AES_256, user_pw="canal-museum", owner_pw="owner-only")
    w("damaged.pdf", files["school.pdf"][:900]); w("not really.pdf", b"This is plain text with the wrong ending.")
    w("empty.pdf", b"")
    long = "A very long document name that somebody typed because their scanner software asked for one and they had a lot to say about it " * 2
    w(long[:200].strip() + ".pdf", files["school.pdf"])
    w("Ünïcode – 请求书 & Co #1.pdf", files["home-policy.pdf"])
    from email.message import EmailMessage
    m = EmailMessage(); m["From"] = "Heliotrope Energy <bills@heliotrope-energy.example>"; m["To"] = "rosalind@example.test"; m["Subject"] = "Your December statement"; m["Date"] = "Wed, 02 Dec 2026 08:15:00 +0000"
    m.set_content("Your statement is attached."); m.add_attachment(letter(["Heliotrope Energy", "Sunward Park"], "#c2571a", ["# Electricity statement", "Statement date\t02 December 2026", "Account number\tHE-2290-771"], None, "Invented", ("Amount due", "£142.10"), style="block"), maintype="application", subtype="pdf", filename="statement.pdf")
    j = io.BytesIO(); Image.new("RGB", (60, 20), "red").save(j, "PNG"); m.add_attachment(j.getvalue(), maintype="image", subtype="png", filename="logo.png")
    w("statement mail.eml", m.as_bytes())
    os.makedirs(os.path.join(FIX, "..", "scanner"), exist_ok=True)
    for i, n in enumerate(["garage.pdf", "dentist.pdf", "school.pdf"]): scan(raster(files[n]), [0.9, -1.4, 0][i]).save(os.path.join(FIX, "..", "scanner", f"page{i+1}.jpg"), quality=80)

main()
