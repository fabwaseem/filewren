# Filewren design

**A tidy bureau.** The kind that stood in a hallway: a grid of small drawers with card labels, a tray on top for today's post, and a writing surface with a green blotter. Someone sits down with ten letters and wants to stand up again in three minutes, sure that each one can be found.

The furniture is the navigation: the drawers on the left are real targets, the page lies on dark green, and what the program read is typed on a manila slip. No serif, no white panels, no card grid, no accent-coloured buttons.

## Colour

| Token | Light | Dark | Use |
|---|---|---|---|
| `birch` | `#D9CDB4` | `#241F19` | The bureau: title bar and left side |
| `front` | `#E9DFC9` | `#322B23` | Drawer fronts, buttons |
| `shelf` | `#F3EDDF` | `#1B1814` | Lists and pages of settings |
| `lift` | `#FBF7EC` | `#2B251F` | Menus, dialogs, fields |
| `manila` | `#F1D9A2` | `#54452B` | Paper that Filewren handles: the filing slip, the row or finding in hand, the index tabs of the Lookout |
| `blotter` | `#5C6B5E` | `#161B17` | Under the page |
| `ink` | `#2A241B` | `#EFE7D7` | Text; and the primary button, black as a typewriter ribbon |
| `soft` | `#5B4F3D` | `#B9AC96` | Secondary text |
| `line` / `edge` | `#CBBD9F` / `#8B7B5E` | `#40372C` / `#80715A` | Rules / borders of controls |
| `stamp` | `#A12820` | `#FF9C8C` | **Dates, and only dates.** Also a due reminder, which is a date |
| `sure` / `maybe` | `#2E6140` / `#7D4A00` | `#9CCBA5` / `#F0BE73` | Checked by you / a guess |

Red means *when*. It is never used for a button, not even for deleting. An error is written in words with a sign, in `maybe`.

Dark is the same bureau in the evening: smoked wood, slips dimmed to the colour of a paper bag. Pages stay white, slightly dimmed, because letters are.

## Type

- **Mulish** for everything Filewren says: 13 px, 12 for the small print, 15 and 21 for headings.
- **Courier Prime** for everything Filewren *read* or you typed on a slip: dates, senders, amounts, file names. 14 px. If it is typewritten, it came from a paper. The interface never uses it for its own labels.

Both OFL, bundled.

## Shape and depth

4 px grid, controls 30 px, list rows 58 px, drawers 54 px high. Drawer fronts have a 2 px radius and a real bevel (light top edge, dark lower edge). Slips have one clipped corner and a punched hole. Fields on a slip are typewriter lines, not boxes. Only the page and the slip cast shadows.

## Signature: the slip lands in its drawer

Everything known about a document is on one manila slip beside it. Pressing Enter stamps the date on it, the slip shrinks towards its drawer, the drawer slides out 5 px to take it, and the next letter is already on the blotter. 220 ms in all, never blocking the next key. With reduced motion the drawer's card is highlighted instead.

## The Lookout: index tabs on a rail

Regular papers stand on a rail like the tabs of a card index, one per month. A paper is a manila tab. A missing one leaves a dashed, open place with a question mark, in `maybe`; the next one expected is only dotted. The gap is the message, so it is the one shape on the page that is not filled. Findings are sentences with a verb, never scores or charts, and beside each stand the papers it rests on.

## Guesses are never dressed as facts

A value Filewren guessed is typed in `maybe` with a dotted line and one of three words: *likely*, *unsure*, *a guess*. Pointing at it says why, and draws a box on the page around the words it came from. Once a person has filed the slip, the value turns to plain ink. Documents filed without looking keep an open circle in every list.

## Layout

```
┌ title bar: wren, search across the middle, window buttons ───────────────┐
│ tray (inbox)   │ pile / list    │ blotter              │ filing slip     │
│ ┌────┐┌────┐   │ sender         │   ┌────────────┐     │  ╭ ◦ ──────╲    │
│ │Tax ││Car │   │ kind, date     │   │   page     │     │  │ 14 DEC  │    │
│ └────┘└────┘   │ …              │   │            │     │  │ sender… │    │
│ reminders …    │                │   └────────────┘     │  ╰─────────╯    │
└──────────────────────────────────────────────────────────────────────────┘
```

The same three panes serve the inbox, a drawer and a search. With nothing selected the list takes the whole width and becomes a table. Under 1200 px the slip lies over the blotter's right side and the list narrows; under 1100 px the pile becomes a strip.

Messages appear in a strip of their own at the foot of the bureau. They push nothing, cover nothing and never take the keyboard.

## Motion

120 ms menus, 160 ms dialogs, 220 ms the slip. Nothing moves while typing, searching or paging.

## Voice

Plain and short. “File it”, “Set aside”, “Not a bill”. Errors say what happened and what to do. Deleting always says where the file goes.
