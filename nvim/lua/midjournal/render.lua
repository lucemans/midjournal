--- How a token looks in the buffer.
---
--- The link syntax is hidden and what stays is an icon, the label, and the
--- title of the record behind it. The line under the cursor is left alone, so
--- what you edit is always what is in the file.

local M = {}

local function glyph(codepoint)
  return vim.fn.nr2char(codepoint)
end

--- Nerd font octicons, as codepoints rather than as the glyphs themselves.
---
--- A glyph pasted into source is one editor, one locale and one pipe away
--- from becoming an empty string, and an empty icon draws as nothing at all
--- rather than as an error. The name beside each one is the font's own, so
--- `oct-git_pull_request` can be looked up and checked against the font.
---
--- Override any of them in setup() if your font disagrees.
local defaults = {
  pr = {
    open = glyph(0xf407), -- oct-git_pull_request
    merged = glyph(0xf419), -- oct-git_merge
    closed = glyph(0xf4dc), -- oct-git_pull_request_closed
    draft = glyph(0xf4dd), -- oct-git_pull_request_draft
    reviewed = glyph(0xf441), -- oct-eye
  },
  issue = {
    open = glyph(0xf41b), -- oct-issue_opened
    closed = glyph(0xf41d), -- oct-issue_closed
  },
  commit = { open = glyph(0xf417) }, -- oct-git_commit
  meeting = { open = glyph(0xf455) }, -- oct-calendar
  unknown = { open = glyph(0xf420) }, -- oct-question
}

--- One hue per state, named after the state rather than the colour, and
--- `default = true` so a colourscheme that defines them wins.
local highlights = {
  MidjournalOpen = { fg = "#3fb950" },
  MidjournalMerged = { fg = "#a371f7" },
  MidjournalClosed = { fg = "#f85149" },
  MidjournalDraft = { fg = "#8b949e" },
  MidjournalCommit = { fg = "#58a6ff" },
  MidjournalReviewed = { fg = "#d29922" },
  MidjournalUnknown = { fg = "#8b949e" },
  MidjournalTitle = { link = "Comment" },
}

function M.setup(icons)
  M.icons = vim.tbl_deep_extend("force", vim.deepcopy(defaults), icons or {})
  for name, value in pairs(highlights) do
    vim.api.nvim_set_hl(0, name, vim.tbl_extend("force", value, { default = true }))
  end
end

--- The state of a token, which is the last thing that happened to it.
---
--- Events accumulate, so `merged` beats `opened`: what you want to see is
--- where the thing ended up, not where it started.
local function state(token)
  local events = token.events or {}
  for _, event in ipairs({ "merged", "closed", "draft", "reviewed" }) do
    if vim.tbl_contains(events, event) then
      return event
    end
  end
  return "open"
end

function M.icon(token)
  if not token.kind then
    return M.icons.unknown.open, "MidjournalUnknown"
  end

  local set = M.icons[token.kind] or M.icons.unknown
  local where = state(token)
  local group = ({
    merged = "MidjournalMerged",
    closed = "MidjournalClosed",
    draft = "MidjournalDraft",
    reviewed = "MidjournalReviewed",
  })[where] or (token.kind == "commit" and "MidjournalCommit" or "MidjournalOpen")

  return set[where] or set.open or M.icons.unknown.open, group
end

return M
