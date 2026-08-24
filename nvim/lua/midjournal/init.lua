--- The plugin reads through the binary. `midjournal` is the only thing that
--- knows the journal layout, the record format or where a day lives, so lua
--- never parses a path, a link or a record.

local render = require("midjournal.render")

local M = {}

local defaults = {
  cmd = "midjournal",
  -- Show the day a note belongs to above the window, so a split reads
  -- `2026-08-21` rather than the fourth copy of `note.md`.
  winbar = true,
  -- Hide the link syntax, and show an icon and the record's title instead.
  decorate = true,
  -- Nerd font glyphs per kind and state. See render.lua for the defaults.
  icons = {},
}

local options = vim.deepcopy(defaults)
local cached
local watching = {}
local namespace = vim.api.nvim_create_namespace("midjournal")

local function notify(message, level)
  vim.notify(message, level or vim.log.levels.INFO, { title = "midjournal" })
end

local function run(args, on_done, stdin)
  local command = vim.list_extend({ options.cmd }, args)

  -- vim.system throws when the binary is not on PATH, which is the one
  -- failure a user hits before anything else works.
  local ok, handle = pcall(vim.system, command, { text = true, stdin = stdin }, on_done)
  if not ok then
    local message = ("cannot run `%s`: %s"):format(options.cmd, handle)
    if on_done then
      return on_done({ code = 1, stderr = message })
    end
    return nil, message
  end

  if on_done then
    return handle
  end

  local result = handle:wait()
  if result.code ~= 0 then
    local message = vim.trim(result.stderr or "")
    if message == "" then
      message = ("%s exited with %d"):format(options.cmd, result.code)
    end
    return nil, message
  end
  return vim.trim(result.stdout or "")
end

local function decode(output, what)
  -- luanil turns a JSON null into nil rather than vim.NIL, so `or` works.
  local ok, value = pcall(vim.json.decode, output, { luanil = { object = true } })
  if not ok then
    return nil, ("cannot read the output of `%s %s`"):format(options.cmd, what)
  end
  return value
end

local function run_json(args)
  local output, err = run(args)
  if not output then
    return nil, err
  end
  return decode(output, table.concat(args, " "))
end

--- The resolved configuration and today's note, as the binary sees it.
--- @param refresh boolean|nil ask again instead of using the cached answer
function M.info(refresh)
  if cached and not refresh then
    return cached
  end

  local decoded, err = run_json({ "info", "--json" })
  if not decoded then
    return nil, err
  end

  cached = decoded
  return cached
end

--- Create a day's note if it is missing, and open it.
--- @param named string|nil `today`, `yesterday` or `tomorrow`
function M.open(named)
  local path, err = run({ named or "today", "--path" })
  if not path then
    return notify(err, vim.log.levels.ERROR)
  end

  cached = nil
  vim.cmd.edit(vim.fn.fnameescape(path))
end

--- The day a journal note belongs to, or nil for any other buffer.
function M.label(bufnr)
  bufnr = bufnr or 0
  local name = vim.api.nvim_buf_get_name(bufnr)
  if name == "" then
    return nil
  end

  local info = M.info()
  if not info then
    return nil
  end

  local directory = vim.fs.normalize(info.directory)
  local path = vim.fs.normalize(name)
  if path:sub(1, #directory + 1) ~= directory .. "/" then
    return nil
  end

  local year, month, day = path:match("(%d%d%d%d)/(%d%d)/(%d%d)/note%.md$")
  if not year then
    return nil
  end
  return ("%s-%s-%s"):format(year, month, day)
end

--- Draw every token in a buffer: hide the link, show an icon and a title.
---
--- One call for the whole buffer rather than one per token, because a lookup
--- walks the journal backwards and there is no index to ask instead.
---
--- The buffer is sent rather than the path, because a decoration is a set of
--- byte offsets into lines and an unwritten edit has already moved them. The
--- file on disk would answer about a note you are no longer looking at.
function M.decorate(bufnr)
  bufnr = bufnr or vim.api.nvim_get_current_buf()
  if not vim.api.nvim_buf_is_valid(bufnr) then
    return
  end
  if not M.label(bufnr) then
    return vim.api.nvim_buf_clear_namespace(bufnr, namespace, 0, -1)
  end

  local tick = vim.b[bufnr].changedtick
  local text = table.concat(vim.api.nvim_buf_get_lines(bufnr, 0, -1, false), "\n")

  run({ "tokens", "-" }, vim.schedule_wrap(function(result)
    -- An answer about a buffer that has since changed is an answer about the
    -- wrong offsets. Drop it: the edit that overtook it scheduled its own.
    if not vim.api.nvim_buf_is_valid(bufnr) or vim.b[bufnr].changedtick ~= tick then
      return
    end
    if result.code ~= 0 then
      return
    end

    local tokens = decode(vim.trim(result.stdout or ""), "tokens")
    if not tokens then
      return
    end

    vim.api.nvim_buf_clear_namespace(bufnr, namespace, 0, -1)
    vim.b[bufnr].midjournal_tokens = tokens
    local titled = {}

    for _, token in ipairs(tokens) do
      local line = token.line - 1
      local icon, group = render.icon(token)

      -- `invalidate` so deleting the line takes the decoration with it, and
      -- `undo_restore = false` so undo does not bring a stale one back. A
      -- redraw follows either way, but not before the screen has been seen.
      local common = { invalidate = true, undo_restore = false }

      -- The icon sits where the opening bracket was, so the text does not move.
      pcall(
        vim.api.nvim_buf_set_extmark,
        bufnr,
        namespace,
        line,
        token.start,
        vim.tbl_extend("force", common, {
          end_col = token.label_start,
          conceal = "",
          virt_text = { { icon .. " ", group } },
          virt_text_pos = "inline",
        })
      )
      pcall(
        vim.api.nvim_buf_set_extmark,
        bufnr,
        namespace,
        line,
        token.label_start,
        vim.tbl_extend("force", common, { end_col = token.label_end, hl_group = group })
      )
      pcall(
        vim.api.nvim_buf_set_extmark,
        bufnr,
        namespace,
        line,
        token.label_end,
        vim.tbl_extend("force", common, { end_col = token["end"], conceal = "" })
      )

      if token.title and not titled[token.line] then
        titled[token.line] = true
        pcall(
          vim.api.nvim_buf_set_extmark,
          bufnr,
          namespace,
          line,
          0,
          vim.tbl_extend("force", common, {
            end_col = #(vim.api.nvim_buf_get_lines(bufnr, line, line + 1, false)[1] or ""),
            virt_text = { { "  " .. token.title, "MidjournalTitle" } },
            virt_text_pos = "eol",
            hl_mode = "combine",
          })
        )
      end
    end
  end), text)
end

--- Redraw once the typing stops, rather than on every keystroke.
---
--- Each redraw is a process and a walk of the journal, which is cheap once and
--- wasteful sixty times a second.
local pending
function M.schedule_decorate(bufnr)
  if pending then
    pending:stop()
  end
  pending = vim.defer_fn(function()
    pending = nil
    M.decorate(bufnr)
  end, 200)
end

--- Every record whose title or id matches, most recent first.
function M.search(query, limit)
  local args = { "find" }
  if query and query ~= "" then
    table.insert(args, query)
  end
  vim.list_extend(args, { "--json", "--limit", tostring(limit or 200) })
  return run_json(args)
end

--- Pull a day of GitHub activity, without blocking the editor.
function M.sync(date, on_done)
  local args = { "sync" }
  if date and date ~= "" then
    table.insert(args, date)
  end

  notify("syncing" .. (date and date ~= "" and (" " .. date) or "") .. "...")
  run(
    args,
    vim.schedule_wrap(function(result)
      if result.code ~= 0 then
        return notify(vim.trim(result.stderr or "sync failed"), vim.log.levels.ERROR)
      end

      local report = vim.trim(result.stdout or "")
      notify(report ~= "" and report or "nothing new")

      -- The note changed on disk under an editor that has it open.
      vim.cmd("checktime")
      cached = nil
      M.decorate()
      if on_done then
        on_done()
      end
    end)
  )
end

--- A telescope picker over records. Opens the day a record belongs to.
function M.picker(query)
  local ok, pickers = pcall(require, "telescope.pickers")
  if not ok then
    return notify("telescope is not installed", vim.log.levels.ERROR)
  end
  local finders = require("telescope.finders")
  local conf = require("telescope.config").values
  local actions = require("telescope.actions")
  local state = require("telescope.actions.state")

  local hits, err = M.search(query)
  if not hits then
    return notify(err, vim.log.levels.ERROR)
  end

  pickers
    .new({}, {
      prompt_title = "midjournal",
      finder = finders.new_table({
        results = hits,
        entry_maker = function(hit)
          local icon = render.icon({ kind = hit.record.kind, events = hit.record.events })
          local display = ("%s %s  %s  %s"):format(icon, hit.day, hit.label, hit.record.title)
          return {
            value = hit,
            display = display,
            ordinal = display .. " " .. hit.record.id,
            path = hit.note,
          }
        end,
      }),
      sorter = conf.generic_sorter({}),
      previewer = conf.file_previewer({}),
      attach_mappings = function(bufnr)
        actions.select_default:replace(function()
          local entry = state.get_selected_entry()
          actions.close(bufnr)
          vim.cmd.edit(vim.fn.fnameescape(entry.value.note))
        end)
        return true
      end,
    })
    :find()
end

--- What the binary resolved, in a message, for when something looks wrong.
function M.status()
  local info, err = M.info(true)
  if not info then
    return notify(err, vim.log.levels.ERROR)
  end

  notify(table.concat({
    ("directory  %s"):format(info.directory),
    ("config     %s"):format(info.config or "none, using defaults"),
    ("template   %s"):format(info.template or "built in"),
    ("rollover   %02d:00"):format(info.rollover_hour),
    ("today      %s (%s, week %d)"):format(info.date, info.weekday, info.week),
    ("note       %s"):format(info.path),
    ("state      %s"):format(info.exists and "written" or "not created yet"),
    ("carry      %s"):format(info.carries and "on" or "off"),
    ("github     %s"):format(info.github_token),
  }, "\n"))
end

--- Dates relative to the journal's today, which is not the wall clock's.
---
--- The rollover hour decides which day you are in, so these are worked out
--- from what the binary calls today rather than from `os.date`.
function M.dates()
  local info = M.info()
  if not info then
    return {}
  end

  local year, month, day = info.date:match("(%d+)-(%d+)-(%d+)")
  -- Midday, so a daylight saving shift cannot move the answer.
  local noon = os.time({
    year = tonumber(year),
    month = tonumber(month),
    day = tonumber(day),
    hour = 12,
  })

  return {
    { word = "today", date = info.date },
    { word = "yesterday", date = os.date("%Y-%m-%d", noon - 86400) },
    { word = "tomorrow", date = os.date("%Y-%m-%d", noon + 86400) },
  }
end

function M.setup(opts)
  options = vim.tbl_deep_extend("force", vim.deepcopy(defaults), opts or {})
  cached = nil
  render.setup(options.icons)

  local ok, cmp = pcall(require, "cmp")
  if ok then
    cmp.register_source("midjournal", require("midjournal.completion").source(M))
  end

  local group = vim.api.nvim_create_augroup("midjournal", { clear = true })

  vim.api.nvim_create_autocmd({ "BufWinEnter", "BufWritePost" }, {
    group = group,
    pattern = "*/note.md",
    callback = function(event)
      local label = M.label(event.buf)
      vim.b[event.buf].midjournal_date = label
      if not label then
        return
      end

      if options.winbar then
        vim.wo.winbar = label
      end
      if options.decorate then
        -- Concealing needs somewhere to conceal into, and the cursor line is
        -- left alone so what you edit is what is in the file.
        vim.wo.conceallevel = 2
        vim.wo.concealcursor = ""
        M.watch(event.buf)
        M.decorate(event.buf)
      end
    end,
  })

end

--- Watch a buffer for changes, whatever made them.
---
--- An edit moves the offsets a decoration was drawn at, and without a redraw
--- moving a line leaves its title behind on the line that took its place.
--- `on_lines` is used rather than `TextChanged` because it fires for every
--- change: yours, an undo, a formatter, another plugin.
function M.watch(bufnr)
  if watching[bufnr] then
    return
  end
  watching[bufnr] = true

  vim.api.nvim_buf_attach(bufnr, false, {
    -- A fast callback: schedule, and touch nothing else. `watching` is a plain
    -- lua table rather than a buffer variable for the same reason.
    on_lines = function()
      if not watching[bufnr] then
        return true
      end
      M.schedule_decorate(bufnr)
    end,
    on_detach = function()
      watching[bufnr] = nil
    end,
  })
end

return M
