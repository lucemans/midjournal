local M = {}

local HEADING = "## activity"

--- The list items under the `## activity` heading, with the row each sits on.
--- The section ends at the next heading of any level, which is the same rule
--- the rust side uses when it appends to it.
function M.activity(bufnr)
  local lines = vim.api.nvim_buf_get_lines(bufnr, 0, -1, false)
  local found = {}
  local inside = false

  for number, line in ipairs(lines) do
    if line:match("^#+ ") then
      inside = vim.trim(line) == HEADING
    elseif inside and line:match("^%s*[%-%*%+] ") then
      table.insert(found, { row = number - 1, text = line })
    end
  end

  return found
end

--- How a row reads in the list: the same icon, label and title the buffer
--- draws over the link, so picking one is recognising what is already on
--- screen. The label is sliced out of the line by the offsets the binary gave,
--- which is what the buffer conceals down to as well.
local function chunks(text, tokens, row)
  local render = require("midjournal.render")

  for _, token in ipairs(tokens or {}) do
    if token.line - 1 == row then
      local icon, group = render.icon(token)
      local shown = { { icon .. " ", group } }
      table.insert(shown, { text:sub(token.label_start + 1, token.label_end), group })
      if token.title then
        table.insert(shown, { "  " .. token.title, "MidjournalTitle" })
      end
      return shown
    end
  end

  local plain = text:gsub("^%s*[%-%*%+]%s*", ""):gsub("%[([^%]]*)%]%b()", "%1")
  return { { plain, "MidjournalTitle" } }
end

--- Pick activity lines and move them to the cursor. They are moved rather than
--- copied, because the point is to file the event where it belongs and a
--- duplicate left behind under `## activity` is the thing being tidied away.
function M.pull(bufnr)
  local rows = M.activity(bufnr)
  if #rows == 0 then
    return vim.notify(
      "no `## activity` items in this note",
      vim.log.levels.WARN,
      { title = "midjournal" }
    )
  end

  local cursor = vim.api.nvim_win_get_cursor(0)[1] - 1
  local tokens = vim.b[bufnr].midjournal_tokens
  local entries = {}
  for _, row in ipairs(rows) do
    table.insert(entries, {
      chunks = chunks(row.text, tokens, row.row),
      row = row.row,
      line = row.text,
    })
  end

  local chosen = require("midjournal.pick").open("activity, space marks", entries, true)
  if not chosen or #chosen == 0 then
    return
  end

  local moving = {}
  for _, entry in ipairs(chosen) do
    table.insert(moving, entry)
  end
  -- Bottom up, so removing one does not move the row of the next.
  table.sort(moving, function(left, right)
    return left.row > right.row
  end)

  local indent = vim.api.nvim_buf_get_lines(bufnr, cursor, cursor + 1, false)[1] or ""
  indent = indent:match("^(%s*)") or ""

  local written = {}
  for _, entry in ipairs(moving) do
    if entry.row == cursor then
      return vim.notify(
        "that line is where the cursor already is",
        vim.log.levels.WARN,
        { title = "midjournal" }
      )
    end
    table.insert(written, 1, indent .. vim.trim(entry.line))
    vim.api.nvim_buf_set_lines(bufnr, entry.row, entry.row + 1, false, {})
  end

  -- Every removal above the cursor pulls it up by one line.
  local above = 0
  for _, entry in ipairs(moving) do
    if entry.row < cursor then
      above = above + 1
    end
  end

  local at = cursor - above + 1
  vim.api.nvim_buf_set_lines(bufnr, at, at, false, written)
  vim.notify(
    ("moved %d up from activity"):format(#written),
    vim.log.levels.INFO,
    { title = "midjournal" }
  )
end

return M
