local M = {}

local namespace = vim.api.nvim_create_namespace("midjournal.item")

-- Every group is `default = true`, so a colourscheme or an explicit
-- nvim_set_hl wins. A keyword also gets its own `Midjournal<KEYWORD>` group
-- linked to one of these four, which is how you colour WAITING on its own
-- without the plugin needing an option for it.
--
-- The four follow the shape of a sequence rather than any particular keyword:
-- the sequence opens with the state work starts in, passes through states it
-- is still in, and ends in the one state that counts as finishing.
local highlights = {
  MidjournalTodoKeyword = { fg = "#ffa657", bg = "#3a2a16", bold = true },
  MidjournalOpenKeyword = { fg = "#79c0ff", bg = "#13273d", bold = true },
  MidjournalDoneKeyword = { fg = "#7ee787", bg = "#16301c", bold = true },
  MidjournalShutKeyword = { fg = "#8b949e", bg = "#24282e", bold = true },
  MidjournalTag = { fg = "#a5d6ff", bg = "#132c40" },
  -- Five is the one to do first and zero is the one to do last, so the ramp
  -- runs hot to cold rather than being five arbitrary colours.
  MidjournalPriority5 = { fg = "#ff7b72", bg = "#3d1c1a", bold = true },
  MidjournalPriority4 = { fg = "#ffa657", bg = "#3a2a16", bold = true },
  MidjournalPriority3 = { fg = "#e3b341", bg = "#332a12", bold = true },
  MidjournalPriority2 = { fg = "#7ee787", bg = "#16301c", bold = true },
  MidjournalPriority1 = { fg = "#79c0ff", bg = "#13273d", bold = true },
  MidjournalPriority0 = { fg = "#8b949e", bg = "#24282e", bold = true },
  MidjournalPriority = { fg = "#8b949e", bg = "#24282e", bold = true },
  MidjournalDate = { fg = "#d2a8ff" },
  MidjournalDateDue = { fg = "#ffa198", bold = true },
  MidjournalRepeat = { fg = "#8b949e" },
  MidjournalHint = { fg = "#6e7681", italic = true },
}

--- The keyword sequence, read from the `todo` line of `midjournal info --json`.
function M.sequence(written)
  local before, after = written:match("^(.-)|(.*)$")
  if not before then
    return nil
  end

  local todo = { keywords = {}, rank = {}, closed = {}, open_first = nil, done_first = nil }
  for word in before:gmatch("%S+") do
    table.insert(todo.keywords, word)
    todo.rank[word] = #todo.keywords
    todo.open_first = todo.open_first or word
  end
  for word in after:gmatch("%S+") do
    table.insert(todo.keywords, word)
    todo.rank[word] = #todo.keywords
    todo.closed[word] = true
    todo.done_first = todo.done_first or word
  end

  if not todo.open_first or not todo.done_first then
    return nil
  end
  return todo
end

function M.setup()
  for name, value in pairs(highlights) do
    vim.api.nvim_set_hl(0, name, vim.tbl_extend("force", value, { default = true }))
  end
end

--- A highlight group name takes letters, digits and underscores only, so a
--- keyword like IN-PROGRESS becomes MidjournalIN_PROGRESS.
function M.group(keyword)
  return "Midjournal" .. keyword:gsub("%W", "_")
end

--- `MidjournalPriority3` for a rank that has its own colour, the plain group
--- for a digit outside the range the picker offers.
function M.priority_group(rank)
  local named = "MidjournalPriority" .. tostring(rank)
  return highlights[named] and named or "MidjournalPriority"
end

local function link_keywords(todo)
  for _, keyword in ipairs(todo.keywords) do
    local to
    if keyword == todo.open_first then
      to = "MidjournalTodoKeyword"
    elseif keyword == todo.done_first then
      to = "MidjournalDoneKeyword"
    elseif todo.closed[keyword] then
      to = "MidjournalShutKeyword"
    else
      to = "MidjournalOpenKeyword"
    end

    vim.api.nvim_set_hl(0, M.group(keyword), { link = to, default = true })
  end
end

--- Whitespace separated words of `text` from byte `from`, as 1-based inclusive
--- ranges, which is what string.sub and string.find already speak.
local function words(text, from)
  local found = {}
  local index = from

  while true do
    local start, stop = text:find("%S+", index)
    if not start then
      return found
    end
    table.insert(found, { text = text:sub(start, stop), start = start, stop = stop })
    index = stop + 1
  end
end

--- `:infra:` or `:infra:urgent:`, every part filled. Matches the rust side, so
--- `::std::fmt` and `3:4:5` stay prose.
local function is_tags(word)
  if #word < 3 or word:sub(1, 1) ~= ":" or word:sub(-1) ~= ":" then
    return false
  end

  local inner = word:sub(2, -2)
  local from = 1
  while true do
    local colon = inner:find(":", from, true)
    local part = colon and inner:sub(from, colon - 1) or inner:sub(from)
    if part == "" or part:match("[^%w_%-]") then
      return false
    end
    if not colon then
      return true
    end
    from = colon + 1
  end
end

--- `>2026-10-01` or `!2026-10-01`, giving the sigil and the ISO date.
local function date_of(word)
  local sigil, rest = word:match("^([>!])(.+)$")
  if not sigil then
    return nil
  end

  local iso = rest:match("^%d%d%d%d%-%d%d%-%d%d$")
  if iso then
    return sigil, iso
  end
  local year, month, day = rest:match("^(%d%d%d%d)[/.](%d%d)[/.](%d%d)$")
  if not year then
    year, month, day = rest:match("^(%d%d%d%d)(%d%d)(%d%d)$")
  end
  if year then
    return sigil, ("%s-%s-%s"):format(year, month, day)
  end
  return nil
end

--- `15:00` or `15:00-17:00`, matching what the rust side accepts.
local function clock_of(word)
  local from = word:match("^(%d%d:%d%d)$")
  if from then
    return from
  end
  local a, b = word:match("^(%d%d:%d%d)%-(%d%d:%d%d)$")
  return a and (a .. "-" .. b) or nil
end

--- The item on `line`, with byte columns already 0-based for extmarks.
function M.parse(line, todo)
  local indent, bullet = line:match("^([ \t]*)([%-%*%+]) ")
  if not bullet then
    return nil
  end

  local at = #indent + 3 -- 1-based index of the character after "- "
  local rest = line:sub(at)
  local found = { keyword = nil, tags = {}, checkbox = false }

  local box = rest:match("^%[([ xX])%]")
  if box then
    found.checkbox = true
    found.closed = box ~= " "
    found.keyword = found.closed and todo.done_first or todo.open_first
    found.state = { at - 1, at + 2 }
  else
    local word = rest:match("^(%S+)")
    if not word or not todo.rank[word] then
      return nil
    end
    found.keyword = word
    found.closed = todo.closed[word] or false
    found.state = { at - 1, at - 1 + #word }
  end

  local after = words(line, found.state[2] + 1)
  local position = 1

  while position <= #after do
    local word = after[position]
    local span = { word.start - 1, word.stop }
    position = position + 1

    local rank = position == 2 and word.text:match("^%[(%d)%]$")
    local sigil, iso = date_of(word.text)

    if rank then
      found.priority = span
      found.rank = rank
    elseif is_tags(word.text) then
      table.insert(found.tags, span)
    elseif sigil then
      -- A time right after a date belongs to it, the way the rust side reads it.
      local next_word = after[position]
      local at = next_word and clock_of(next_word.text)
      if at then
        span[2] = next_word.stop
        position = position + 1
      end
      if sigil == "!" then
        found.due, found.due_on, found.due_at = span, iso, at
      else
        found.date, found.scheduled, found.at = span, iso, at
      end
    elseif word.text:match("^%+%d+[dwmy]$") then
      found.repeats = span
    end
  end

  return found
end

local function noon(iso)
  local year, month, day = iso:match("(%d+)-(%d+)-(%d+)")
  -- Midday, so a daylight saving shift cannot move the answer.
  return os.time({ year = tonumber(year), month = tonumber(month), day = tonumber(day), hour = 12 })
end

--- How the date reads to a person, and whether it wants attention.
function M.when(iso, today)
  local days = math.floor((noon(iso) - noon(today)) / 86400 + 0.5)

  -- One clause, never two. A cadence is put in front of this, and `monthly,
  -- in 17 days, 1 oct` is three things where the reader wanted one.
  if days == 0 then
    return "today", true
  elseif days == 1 then
    return "tomorrow", false
  elseif days == -1 then
    return "1 day overdue", true
  elseif days < 0 then
    return ("%d days overdue"):format(-days), true
  elseif days < 7 then
    return os.date("%A", noon(iso)):lower(), false
  end
  return os.date("%-d %B", noon(iso)):lower(), false
end

local cadence = { d = "daily", w = "weekly", m = "monthly", y = "yearly" }
local plural = { d = "days", w = "weeks", m = "months", y = "years" }

--- `+1w` as a word, `+3d` as a phrase. The whole point of showing this instead
--- of the marker is that you should not have to decode it.
function M.every(repeats)
  local count, unit = repeats:match("^%+(%d+)([dwmy])$")
  if not count then
    return nil
  end
  if count == "1" then
    return cadence[unit]
  end
  if count == "2" and unit == "w" then
    return "fortnightly"
  end
  return ("every %s %s"):format(count, plural[unit])
end

--- What the date markers say, in words. A repeat leads, because the cadence is
--- the thing you are reminding yourself of, and the next occurrence follows it.
function M.reads(iso, today, repeats, at)
  local when, due = M.when(iso, today)
  if at then
    when = ("%s %s"):format(when, at)
  end
  local every = repeats and M.every(repeats)
  if not every then
    return when, due
  end
  return ("%s, %s"):format(every, when), due
end

--- `editing` is the row the cursor is on. Conceal is already off there, from
--- `concealcursor`, so the words have to come off too or the line shows both
--- what it says and what it means.
function M.decorate(bufnr, info, editing)
  if not vim.api.nvim_buf_is_valid(bufnr) then
    return
  end
  vim.api.nvim_buf_clear_namespace(bufnr, namespace, 0, -1)

  local todo = info and info.todo and M.sequence(info.todo)
  if not todo then
    return
  end
  link_keywords(todo)

  local function mark(row, span, group, extra)
    local options = vim.tbl_extend("force", {
      end_col = span[2],
      hl_group = group,
      invalidate = true,
      undo_restore = false,
    }, extra or {})
    pcall(vim.api.nvim_buf_set_extmark, bufnr, namespace, row, span[1], options)
  end

  --- A cell of the keyword's own colour on each side, so the background reads
  --- as a label rather than as the word having been shaded in.
  local function label(row, _line, span, group)
    mark(row, span, group)
    for _, col in ipairs({ span[1], span[2] }) do
      pcall(vim.api.nvim_buf_set_extmark, bufnr, namespace, row, col, {
        virt_text = { { " ", group } },
        virt_text_pos = "inline",
        invalidate = true,
        undo_restore = false,
      })
    end
  end

  --- The colons of a tag run are punctuation you only need while editing, so
  --- they are concealed. `concealcursor` is empty, which brings them back on
  --- whichever line the cursor is on.
  local function tag(row, line, span)
    local text = line:sub(span[1] + 1, span[2])
    for at = 1, #text do
      if text:sub(at, at) == ":" then
        local col = span[1] + at - 1
        local edge = at == 1 or at == #text
        pcall(vim.api.nvim_buf_set_extmark, bufnr, namespace, row, col, {
          end_col = col + 1,
          conceal = edge and "" or " ",
          invalidate = true,
          undo_restore = false,
        })
      end
    end
    mark(row, span, "MidjournalTag")
  end

  for number, line in ipairs(vim.api.nvim_buf_get_lines(bufnr, 0, -1, false)) do
    local row = number - 1
    local found = M.parse(line, todo)

    -- A heading's tags are what every item under it inherits, so they are
    -- worth seeing at the heading too.
    if line:match("^#+ ") then
      for _, word in ipairs(words(line, 1)) do
        if is_tags(word.text) then
          tag(row, line, { word.start - 1, word.stop })
        end
      end
    end

    if found then
      label(row, line, found.state, M.group(found.keyword))

      if found.priority then
        -- Padded like a keyword, because a background with no room around it
        -- reads as the word having been shaded rather than as a label.
        label(row, line, found.priority, M.priority_group(found.rank))
      end
      for _, span in ipairs(found.tags) do
        tag(row, line, span)
      end
      -- The markers are punctuation you only need while editing, so they are
      -- concealed and what they mean is drawn in their place. `concealcursor`
      -- is empty, which brings the real text back on the line you are on.
      if found.due and row ~= editing then
        local when, late = M.when(found.due_on, info.date)
        if found.due_at then
          when = ("%s %s"):format(when, found.due_at)
        end
        mark(row, found.due, late and "MidjournalDateDue" or "MidjournalDate", {
          conceal = "",
          virt_text = { { "due " .. when, late and "MidjournalDateDue" or "MidjournalDate" } },
          virt_text_pos = "inline",
        })
      elseif found.due then
        mark(row, found.due, "MidjournalDateDue")
      end

      if found.date and row ~= editing then
        local repeats = found.repeats and line:sub(found.repeats[1] + 1, found.repeats[2])
        local reads, due = M.reads(found.scheduled, info.date, repeats, found.at)
        local group = due and "MidjournalDateDue" or "MidjournalDate"

        -- `>date +1m` is one run to a reader, so when they sit together it is
        -- concealed as one and the space between them goes with it.
        local together = found.repeats and found.repeats[1] == found.date[2] + 1
        local span = { found.date[1], together and found.repeats[2] or found.date[2] }

        mark(row, span, group, {
          conceal = "",
          virt_text = { { reads, group } },
          virt_text_pos = "inline",
        })
        if found.repeats and not together then
          mark(row, found.repeats, group, { conceal = "" })
        end
      elseif found.date then
        mark(row, found.date, "MidjournalDate")
        if found.repeats then
          mark(row, found.repeats, "MidjournalRepeat")
        end
      elseif found.repeats then
        mark(row, found.repeats, "MidjournalRepeat")
      end
    end
  end
end

local function rewrite(bufnr, row, found, keyword)
  vim.api.nvim_buf_set_text(bufnr, row, found.state[1], row, found.state[2], { keyword })
end

--- The item under the cursor, or nil with a message saying why not.
local function under_cursor(bufnr, info)
  local todo = info and info.todo and M.sequence(info.todo)
  if not todo then
    return nil, "cannot read the todo sequence"
  end

  local row = vim.api.nvim_win_get_cursor(0)[1] - 1
  local line = vim.api.nvim_buf_get_lines(bufnr, row, row + 1, false)[1] or ""
  local found = M.parse(line, todo)
  if not found then
    return nil, "no item on this line"
  end
  return { row = row, found = found, todo = todo }
end

--- Move the state along the sequence, wrapping. Cycling always writes a
--- keyword, including over a `[ ]`, because the checkbox can only say two of
--- the states and cycling is how you reach the rest.
function M.cycle(bufnr, step, info)
  local at, why = under_cursor(bufnr, info)
  if not at then
    return vim.notify(why, vim.log.levels.WARN, { title = "midjournal" })
  end

  local count = #at.todo.keywords
  local rank = (at.todo.rank[at.found.keyword] - 1 + step) % count
  rewrite(bufnr, at.row, at.found, at.todo.keywords[rank + 1])
end

local function inside(span, col)
  return span and col >= span[1] and col < span[2]
end

local function pick_state(bufnr, at)
  local entries = {}
  for _, keyword in ipairs(at.todo.keywords) do
    table.insert(entries, { text = keyword, group = M.group(keyword) })
  end

  local chosen = require("midjournal.pick").open("state", entries)
  if chosen then
    rewrite(bufnr, at.row, at.found, chosen.text)
  end
end

local function pick_priority(bufnr, at)
  local entries = {}
  for rank = 5, 0, -1 do
    table.insert(entries, {
      text = "[" .. rank .. "]",
      key = tostring(rank),
      group = M.priority_group(rank),
    })
  end
  table.insert(entries, { text = "none", group = "MidjournalHint", key = "n" })

  local chosen = require("midjournal.pick").open("priority", entries)
  if not chosen then
    return
  end

  local span = at.found.priority
  local from, to = span[1], span[2]
  local text = chosen.text
  if text == "none" then
    -- Take the space after it too, or the line keeps a gap where it was.
    text = ""
    local line = vim.api.nvim_buf_get_lines(bufnr, at.row, at.row + 1, false)[1] or ""
    if line:sub(to + 1, to + 1) == " " then
      to = to + 1
    end
  end
  vim.api.nvim_buf_set_text(bufnr, at.row, from, at.row, to, { text })
end

--- Free text rather than a list, because a date has too many answers to put in
--- one. The phrase goes to `midjournal date`, so the editor never has to hold a
--- second opinion about what `next monday` means.
local function ask_date(bufnr, at, resolve)
  local line = vim.api.nvim_buf_get_lines(bufnr, at.row, at.row + 1, false)[1] or ""
  local together = at.found.repeats and at.found.repeats[1] == at.found.date[2] + 1
  local to = together and at.found.repeats[2] or at.found.date[2]
  local now = line:sub(at.found.date[1] + 1, to)

  vim.ui.input({ prompt = "when: ", default = "" }, function(said)
    if not said or vim.trim(said) == "" then
      return
    end

    local found, why = resolve(said)
    if not found then
      return vim.notify(why, vim.log.levels.ERROR, { title = "midjournal" })
    end

    -- A day named outright cannot have been misread, so it goes straight in.
    -- Anything counted, named by weekday, or repeating is shown back first.
    if not found.certain then
      local answer = require("midjournal.pick").open(found.reads, {
        { text = "yes", key = "y", group = "MidjournalDate" },
        { text = "type it again", key = "t", group = "MidjournalHint" },
      })
      if not answer then
        return
      end
      if answer.text ~= "yes" then
        return ask_date(bufnr, at, resolve)
      end
    end

    vim.api.nvim_buf_set_text(bufnr, at.row, at.found.date[1], at.row, to, { found.marker })
    if found.dropped then
      vim.notify(
        ("kept the day and the time, not the zone `%s`"):format(found.dropped),
        vim.log.levels.WARN,
        { title = "midjournal" }
      )
    else
      vim.notify(("%s becomes %s"):format(now, found.marker), vim.log.levels.INFO, {
        title = "midjournal",
      })
    end
  end)
end

--- Whichever marker the cursor is sitting on. The state, the priority and the
--- date are different questions, and the key that asks them is the same key.
function M.choose(bufnr, info, resolve)
  local at, why = under_cursor(bufnr, info)
  if not at then
    return vim.notify(why, vim.log.levels.WARN, { title = "midjournal" })
  end

  local col = vim.api.nvim_win_get_cursor(0)[2]
  if inside(at.found.priority, col) then
    return pick_priority(bufnr, at)
  end
  if inside(at.found.state, col) then
    return pick_state(bufnr, at)
  end
  if inside(at.found.date, col) or inside(at.found.repeats, col) then
    return ask_date(bufnr, at, resolve)
  end

  vim.notify(
    "put the cursor on the state, the priority or the date",
    vim.log.levels.WARN,
    { title = "midjournal" }
  )
end

return M
