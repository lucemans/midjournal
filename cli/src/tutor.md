# midjournal tutor

This is a sandbox journal with {{count}} states and four days of history behind
it, ending yesterday, {{yesterday}}. Nothing here touches your real journal.
Everything lives under:

    {{root}}

The tutor was opened with `$MIDJOURNAL_CONFIG` pointing at `{{config}}`, so
every `midjournal` command you run from inside this editor works on the sandbox
and not on your own notes. Check that first, because everything below assumes
it:

    :!midjournal info

The `directory` line must end in `tutor/journal`. If it does not, stop.

Today's note is the window on the left. `ctrl+w h` moves to it and `ctrl+w l`
comes back here. If your editor opened one window rather than two, `:bnext`
reaches the note and `ctrl+w v` splits it beside this text.

To start over at any point, leave the editor and delete the sandbox:

    rm -rf {{root}}

Running `midjournal tutor` again builds it back.

---

## The grammar

An item is a list bullet, then a state, then optional markers.

    - {{todo}} [5] pay rent :home:bills: >{{rent}} +1m

The states come from one sequence, and the `|` in it is the whole rule. Left of
it is still work and carries into tomorrow. Right of it is finished with and
stays where you wrote it. Yours is:

    todo = "{{sequence}}"

`- [ ]` and `- [x]` are shorthand for `{{todo}}` and `{{done}}`, the first
keyword on each side, and a state midjournal changes goes back in the form you
wrote it in. Keywords match exactly and are case sensitive, so
`- Next week we ship` is a bullet rather than an item.

| marker | means |
| --- | --- |
| `[5]` | priority, `5` to do first, `0` to do last. First position only |
| `:home:bills:` | tags. Also valid on a heading, where they reach everything under it |
| `>{{rent}}` | not today's work until that day |
| `15:00`, `15:00-17:00` | a time, and how long it takes. Only right after a date |
| `+1m` | repeat, in `d`, `w`, `m` or `y`. Needs the `>` date to advance |
| `!{{soon}}` | a deadline, which may take a time of its own |

This is org's keyword sequence and org's tags, written on markdown list items.
It is not org's checkboxes, which are a different feature that org's own agenda
ignores.

---

## 1. What the buffer shows you

Go to today's note and read it. Four things are drawn that are not in the file.

**Keywords carry a background, and the colour follows the sequence rather than
the word.** The first open keyword is orange, any later open keyword is blue,
the first closed keyword is green, and anything closed after that is grey. So
`{{todo}}` is orange and `{{done}}` is green. Change the sequence and the
colours follow.

Every keyword also gets its own group, so you can colour one of them on its own
with no option for the plugin to carry:

    vim.api.nvim_set_hl(0, "Midjournal{{waiting}}", { fg = "#d29922", bold = true })

**Tags are highlighted on items and on headings.** A heading's tags are what
every item under it inherits, so they are worth seeing where they are declared.

**A `>` date is not shown, its meaning is.** The file holds
`>{{today}} +1d` and the screen says `daily, today`. `>{{rent}} +1m` reads as a
month and a day, and a bare `>{{soon}}` reads as the weekday it falls on. A date
that is today or past turns red, the rest stay purple.

Put the cursor on one of those lines and the real markers come back, the same
way a link shows its URL when you go to edit it. Move away and the words return.

**A priority is coloured by its rank**, red at `[5]` down through orange,
yellow, green and blue to grey at `[0]`, each on a background of its own. A
`+1m` repeat is grey, so it stays out of the way.

**A github link is drawn as an icon, its label, and the title of the thing it
points at.** Those are under `## activity` at the bottom, and section 5 is about
them.

## 2. Change a state without typing

Put the cursor on `- {{waiting}} chase the flaky signalling test`.

| keys | what it does |
| --- | --- |
| `shift+right` | the next state in the sequence, wrapping |
| `shift+left` | the previous one |
| `ctrl+c c`, `\cc` | pick, for whichever marker the cursor is on |
| `ctrl+c g`, `\cg` | move items out of `## activity` to this line |

The arrows are org's own bindings. Org reaches the picker with `ctrl+c ctrl+t`,
and the second ctrl is the part a terminal usually claims, so here it is
`ctrl+c` and then a plain `c`.

Press `shift+right` four times and watch it go {{cycle}}, recolouring each time.

Now press `ctrl+c` then `c` with the cursor still on the keyword. You get your
own sequence, each keyword in the colour it has in the buffer:

{{states}}

Each row carries a key, the first letter that is free and is not one of `hjkl`,
and pressing it takes that row outright with no enter. `j` and `k` move, `l`
takes the highlighted row, `h` dismisses. Those four belong to movement, so a
keyword beginning with one of them gets no key and is reached by moving.

Then put the cursor on the `[5]` of `write the retry test` and press the same
keys. You get the priorities instead, because the menu asks about the marker you
are on. Five is the one to do first and zero the one to do last, the colours run
hot to cold to match, and the key is the rank itself, so `2` sets `[2]`
outright. `n` takes the marker and its trailing space away.

Last, put the cursor on the date of `renew the tls certificate` and press the
same keys again. A date has too many answers for a list, so it asks for a
phrase:

    when: from friday every 2 weeks

That becomes a `>` date and a `+2w`, and the message line tells you what it made
of it. Try `next monday`, `in 2 weeks`, `every friday`, `monthly`, `tomorrow`.

    :!midjournal date "next monday"

answers the same question from the shell. It is the same parser, so the editor
and the command line can never disagree about what a phrase means.

`from friday monthly at 3pm cest` keeps the friday, the monthly and the 15:00. A
zone is the one thing an item cannot keep, so it says it left `cest` out rather
than pretending otherwise. Try `due friday` and
`tomorrow at 9am due friday at 5pm` too.

Anywhere else on the line, `ctrl+c c` says so rather than guessing which marker
you meant. Adding a priority or a date where there is none means typing `[5]` or
`>{{soon}}` yourself, since there is no marker to aim at.

Now put the cursor on `- [ ] book the boiler service` and press `shift+right`.
It does not become `{{done}}`. The checkbox was already `{{todo}}` as far as
midjournal is concerned, and cycling moves one step along the sequence. Cycling
always writes a keyword, because a checkbox can only say two of the {{count}}
states.

Set `keymaps = false` in `setup()` if you would rather bind these yourself.

## 3. Read yesterday's note, then see what carry did

    :e {{journal}}/{{yesterday_path}}/note.md

Every keyword and marker is in there. Note four things:

- `## open-lavatory :work:` carries a tag, and no item under it repeats it.
- `### boot :urgent:` sits under `## nixos :home:`.
- `- {{done}} land the transport swap` has an open child under it.
- `## errands` mixes keywords and checkboxes on purpose.

Today's note was built from it while you were not looking. Compare them:

    :!diff {{journal}}/{{yesterday_path}}/note.md {{journal}}/{{today_path}}/note.md

Read the diff and find each of these:

- Headings came across, with their tags, in the order they were written.
- `- {{dropped}} rewrite the discovery loop` stayed behind. It is right of the
  `|`, and it is still on {{yesterday}}, which is the record that you gave up on
  it.
- `- {{done}} land the transport swap` stayed behind, but `update the changelog`
  came across on its own, dedented to the margin.
- `- rebuilt twice, both fine` stayed behind. It is a bullet, not an item.
- `renew the tls certificate >{{soon}}` moved to the bottom of `## nixos`,
  because it is not due yet.
- `- {{done}} pay rent >{{rent_last}} +1m` came back open, due `{{rent}}`. A
  closed repeat is what schedules the next one.
- `- [x] read for an hour >{{yesterday}} +1d` came back as `- [ ]`, due today,
  not tomorrow. It kept the checkbox form because that is how you wrote it.

## 4. The agenda

    :!midjournal agenda

Each line is the keyword, the priority, the title with its effective tags, the
heading it sits under, and either how many days it has been carried or when it
is due.

- `write the retry test` says `4d`. It has been in the note since {{oldest}}.
- `shrink the initrd` shows `:home:` and `:urgent:`, and has neither written on
  it. One comes from `## nixos :home:` and the other from `### boot :urgent:`.
- `read for an hour` and `book the boiler service` say `{{todo}}` even though
  they are written as `[ ]`.
- The order is the order your sequence names the keywords in. Reorder the
  sequence and the agenda reorders with it.
- `pay rent` and `renew the tls certificate` are under `later`, because neither
  is today's problem.

Then filter:

    :!midjournal agenda --tag home
    :!midjournal agenda --tag work
    :!midjournal agenda --tag urgent

`--tag home` returns items from two different headings, and none of them has
`:home:` typed on the item. That is heading inheritance doing the work.

The agenda reads any day, not only today:

    :!midjournal agenda yesterday

## 5. File the activity

At the bottom of today's note is `## activity`, which is where
`midjournal sync` puts what you did on github. Each line is a link, drawn as an
icon, its label, and the title behind it.

Leaving them at the bottom is not the point of them. Put the cursor on the line
under `- {{todo}} [5] write the retry test` and press `ctrl+c` then `g`:

    ┌──────────────────────────────────────────────────────────────┐
    │activity, space marks                                         │
    │     open-lavatory#141  Retry on 502 from the signalling peer │
    │     open-lavatory@891501c  Pin the runner image              │
    │     dotfiles#12  Bump the flake inputs                       │
    └──────────────────────────────────────────────────────────────┘

The rows read the way the buffer does, same icon and same colour, so you are
recognising something you have already seen rather than reading a path.

`space` marks a row and moves on, `a` marks all, `enter` takes everything marked
or the highlighted row when nothing is. `j` and `k` move, `h` and `esc` dismiss.

Mark the first two and press `enter`. They are moved to the cursor line and
indented to match it, and they are gone from `## activity`. Moved rather than
copied, because a copy left behind under `## activity` is the thing you were
tidying away. `u` puts it back if you did not mean it.

## 6. Now drive it yourself

In today's note, make these edits, running `:!midjournal agenda` after each one.

1. Change `- [ ] book the boiler service` to `- {{doing}} book the boiler
   service`. It moves down past the `{{todo}}` lines, because `{{doing}}` comes
   later in the sequence. The agenda was already calling that line `{{todo}}`
   while the file said `[ ]`.
2. Put `[5]` on it. It stays in the `{{doing}}` block but rises to the top of
   it. Keyword sorts before priority.
3. Add `:urgent:` to `- {{todo}} update the changelog`, then run
   `:!midjournal agenda --tag urgent` and find it next to `shrink the initrd`.
4. Add `>{{soon}}` to `chase the flaky signalling test`. It moves under `later`,
   and the age column turns into a date.
5. Write `- MAYBE learn some elisp` at the bottom. The agenda ignores it, and so
   will carry, because `MAYBE` is not in your sequence. Then put it in:

       todo = "{{sequence_with_maybe}}"

   in `{{config}}`, run `:!midjournal info` to confirm, then `:Midjournal info`
   so the plugin picks the change up without a restart, then the agenda again.
   It appears after the open keywords that came before it.
6. Add a heading and an item at the end:

       ## reading :learn:

       - {{todo}} finish the jiff docs

   The agenda shows it under `reading`, aged `0d`, because today is the first
   day it exists.

## 7. Watch a day pass

Still in today's note, make these five edits:

1. Mark `pin the kernel` as `{{done}}`.
2. Mark `shrink the initrd` as `{{dropped}}`.
3. Mark `- [ ] read for an hour >{{today}} +1d` as `- [x]`.
4. Mark `pay rent >{{rent}} +1m` as `{{done}}`, even though {{rent}} is weeks
   away. Finishing a repeat early is still finishing it.
5. Change `renew the tls certificate >{{soon}}` to `>{{tomorrow}}`.

If you added `MAYBE`, leave `learn some elisp` alone. It is left of the `|`, so
it carries like any other open state.

Then make tomorrow and read the diff:

    :!midjournal tomorrow --path
    :!diff {{journal}}/{{today_path}}/note.md {{journal}}/{{tomorrow_path}}/note.md

Confirm each of these:

- Everything you closed stayed on {{today}}, which is the record of the day you
  did it. Nothing was deleted.
- `### boot :urgent:` is gone from tomorrow. You dropped the only item under it,
  so the heading had nothing to bring.
- `read for an hour` came back as `- [ ] ... >{{tomorrow}}`. It kept the
  checkbox, and a daily repeat done today is due again tomorrow.
- `pay rent` came back due `{{rent_after}}`, not `{{rent}}`. Closing it consumed
  that occurrence and scheduled the one after.
- `renew the tls certificate` is due tomorrow, so it is no longer held at the
  bottom of `## nixos`.

Then:

    :!midjournal agenda {{tomorrow}}

The tls certificate has left `later` and joined the list above it, and every age
has gone up by one.

---

## Things worth knowing

- A repeat with no `>` date does nothing. `+1m` alone has no date to advance, so
  the item reads as an ordinary open one.
- `:tag:` is only a tag when it stands alone between spaces and every part is
  filled. `::std::fmt` in a sentence is prose, and so is `3:4:5`.
- Ranks are digits. `[#A]` is not a priority, and `[5]` anywhere but the first
  position after the state is not one either.
- Age is matched on the item's text. Reword an item and its count restarts.
- Carry runs only when a note is created. Making tomorrow's note early means
  tomorrow carries nothing more.
- A template with no `{{carry}}` carries nothing at all.
- The colouring is a lua scan of the buffer, so it redraws as you type. The
  github decoration still waits 200ms and shells out, as it always did.
- `:Midjournal refresh` draws everything again if it ever looks stale.
