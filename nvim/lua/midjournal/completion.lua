--- The `@` completion source for nvim-cmp.
---
--- `@` is what you type and never what is stored: accepting an item replaces
--- it with the markdown link the binary derived, or with a plain date.

local render = require("midjournal.render")

local M = {}

function M.source(midjournal)
  local source = {}

  function source:is_available()
    return midjournal.label(vim.api.nvim_get_current_buf()) ~= nil
  end

  function source:get_trigger_characters()
    return { "@" }
  end

  function source:get_keyword_pattern()
    return [[@\S*]]
  end

  function source:complete(request, callback)
    local typed = request.context.cursor_before_line:match("@(%S*)$") or ""
    local row = request.context.cursor.row - 1

    local function edit(text)
      return {
        range = {
          start = { line = row, character = request.offset - 1 },
          ["end"] = { line = row, character = request.context.cursor.col - 1 },
        },
        newText = text,
      }
    end

    local items = {}

    -- Dates first, because they are the only items you can predict, and a
    -- prediction you can rely on is worth more than a better ranked guess.
    for _, entry in ipairs(midjournal.dates()) do
      if entry.word:sub(1, #typed) == typed:lower() then
        table.insert(items, {
          label = "@" .. entry.word,
          kind = vim.lsp.protocol.CompletionItemKind.Value,
          detail = entry.date,
          sortText = "0" .. entry.word,
          textEdit = edit(entry.date),
        })
      end
    end

    -- Then the records, newest first, which on an empty query is today's.
    local hits = midjournal.search(typed, 50) or {}
    for index, hit in ipairs(hits) do
      local icon = render.icon({ kind = hit.record.kind, events = hit.record.events })
      table.insert(items, {
        label = ("%s %s"):format(icon, hit.label),
        filterText = "@" .. hit.label .. " " .. hit.record.title .. " " .. hit.record.id,
        detail = hit.record.title,
        documentation = {
          kind = "markdown",
          value = ("**%s**\n\n%s %s\n\n`%s`"):format(
            hit.record.title,
            hit.day,
            hit.record.kind,
            hit.record.id
          ),
        },
        sortText = ("1%04d"):format(index),
        textEdit = edit(("[%s](%s)"):format(hit.label, hit.url or hit.record.id)),
      })
    end

    callback({ items = items, isIncomplete = true })
  end

  return source
end

return M
