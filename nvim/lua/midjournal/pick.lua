local M = {}

local namespace = vim.api.nvim_create_namespace("midjournal.pick")

local highlights = {
  MidjournalPickPrompt = { fg = "#8b949e", italic = true },
  MidjournalPickKey = { fg = "#e6edf3", bold = true },
  MidjournalPickOn = { bg = "#21262d" },
}

-- Movement owns these, so a keyword beginning with one of them simply gets no
-- letter of its own rather than quietly stealing the ability to move.
local movement = { h = true, j = true, k = true, l = true }

function M.setup()
  for name, value in pairs(highlights) do
    vim.api.nvim_set_hl(0, name, vim.tbl_extend("force", value, { default = true }))
  end
end

local function code(key)
  return vim.api.nvim_replace_termcodes(key, true, false, true)
end

--- One letter per row where the first letter is free, the row's own `key` if it
--- gives one. A row that cannot have a letter is still reachable by moving.
local function letters(entries)
  local taken = {}
  local at = {}

  for index, entry in ipairs(entries) do
    local want = (entry.key or entry.text:match("%a") or ""):lower()
    if want ~= "" and not movement[want] and not taken[want] then
      taken[want] = index
      at[index] = want
    end
  end

  return at, taken
end

local function draw(buf, window, prompt, entries, at, index, chosen)
  local width = #prompt
  local lines = { prompt }
  for position, entry in ipairs(entries) do
    local mark = chosen and (chosen[position] and "*" or " ") or nil
    local line = mark and (" %s %s  %s"):format(mark, at[position] or " ", entry.text)
      or (" %s  %s"):format(at[position] or " ", entry.text)
    width = math.max(width, vim.fn.strdisplaywidth(line))
    table.insert(lines, line)
  end

  vim.bo[buf].modifiable = true
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  vim.bo[buf].modifiable = false

  vim.api.nvim_buf_clear_namespace(buf, namespace, 0, -1)
  vim.api.nvim_buf_set_extmark(buf, namespace, 0, 0, {
    end_col = #prompt,
    hl_group = "MidjournalPickPrompt",
  })

  for position, entry in ipairs(entries) do
    local row = position
    if position == index then
      vim.api.nvim_buf_set_extmark(buf, namespace, row, 0, {
        end_row = row + 1,
        hl_group = "MidjournalPickOn",
        hl_eol = true,
      })
    end
    -- A marker column shifts everything after it two cells to the right.
    local shift = chosen and 2 or 0
    if chosen then
      vim.api.nvim_buf_set_extmark(buf, namespace, row, 1, {
        end_col = 2,
        hl_group = chosen[position] and "MidjournalPickKey" or "MidjournalPickPrompt",
        hl_mode = "combine",
      })
    end
    if at[position] then
      vim.api.nvim_buf_set_extmark(buf, namespace, row, 1 + shift, {
        end_col = 2 + shift,
        hl_group = "MidjournalPickKey",
        hl_mode = "combine",
      })
    end
    local col = 4 + shift
    for _, chunk in ipairs(entry.chunks or { { entry.text, entry.group } }) do
      if chunk[2] then
        vim.api.nvim_buf_set_extmark(buf, namespace, row, col, {
          end_col = col + #chunk[1],
          hl_group = chunk[2],
          hl_mode = "combine",
        })
      end
      col = col + #chunk[1]
    end
  end

  vim.api.nvim_win_set_config(window, {
    relative = "cursor",
    row = 1,
    col = 0,
    width = width + 2,
    height = #lines,
  })
end

--- A small list under the cursor. A letter takes its row outright, `j` and `k`
--- move, `l` and `enter` take the highlighted one, `h` and `esc` dismiss.
---
--- With `many`, space marks a row instead and `enter` takes everything marked,
--- falling back to the highlighted row when nothing is. Returns the chosen
--- entry, or a list of them when `many`, or nil.
---
--- A row says `text` in `group`, or `chunks` of `{ text, group }` when it needs
--- more than one colour across it.
function M.open(prompt, entries, many)
  for _, entry in ipairs(entries) do
    if entry.chunks and not entry.text then
      local parts = {}
      for _, chunk in ipairs(entry.chunks) do
        table.insert(parts, chunk[1])
      end
      entry.text = table.concat(parts)
    end
  end

  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].bufhidden = "wipe"

  local window = vim.api.nvim_open_win(buf, false, {
    relative = "cursor",
    row = 1,
    col = 0,
    width = 20,
    height = #entries + 1,
    style = "minimal",
    border = "single",
    focusable = false,
    noautocmd = true,
  })

  local escape, enter = code("<Esc>"), code("<CR>")
  local down, up = code("<Down>"), code("<Up>")
  -- No letters when marking, because a letter that does not take its row is
  -- a label promising something the key will not do.
  local at, by_letter = letters(many and {} or entries)
  local marked = many and {} or nil
  local index, chosen = 1, nil

  --- Everything marked, in the order it was listed, or the row under the
  --- cursor when nothing is. Picking one of many should not need the space.
  local function taken()
    local out = {}
    for position, entry in ipairs(entries) do
      if marked[position] then
        table.insert(out, entry)
      end
    end
    if #out == 0 then
      out = { entries[index] }
    end
    return out
  end

  local ok, failure = pcall(function()
    while true do
      draw(buf, window, prompt, entries, at, index, marked)
      vim.cmd("redraw")

      local key = vim.fn.getcharstr()
      if key == escape or key == code("<C-c>") or key == "h" then
        return
      elseif key == enter or key == "l" then
        chosen = many and taken() or entries[index]
        return
      elseif many and key == " " then
        marked[index] = not marked[index] or nil
        index = index % #entries + 1
      elseif key == down or key == "j" or key == "\14" then
        index = index % #entries + 1
      elseif key == up or key == "k" or key == "\16" then
        index = (index - 2) % #entries + 1
      elseif many and key == "a" then
        for position = 1, #entries do
          marked[position] = true
        end
      elseif not many and by_letter[key:lower()] then
        chosen = entries[by_letter[key:lower()]]
        return
      end
    end
  end)

  if vim.api.nvim_win_is_valid(window) then
    vim.api.nvim_win_close(window, true)
  end
  vim.cmd("redraw")

  if not ok then
    error(failure)
  end
  return chosen
end

return M
