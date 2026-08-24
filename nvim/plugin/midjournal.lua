if vim.g.loaded_midjournal then
  return
end
vim.g.loaded_midjournal = true

--- A vim command has to start with a capital, so the subcommands live under
--- one `:Midjournal` rather than as `:midjournal sync`.
local subcommands = {
  today = function()
    require("midjournal").open("today")
  end,
  yesterday = function()
    require("midjournal").open("yesterday")
  end,
  tomorrow = function()
    require("midjournal").open("tomorrow")
  end,
  sync = function(argument)
    require("midjournal").sync(argument)
  end,
  find = function(argument)
    require("midjournal").picker(argument)
  end,
  info = function()
    require("midjournal").status()
  end,
  refresh = function()
    require("midjournal").decorate()
  end,
}

--- What `:Midjournal sync <tab>` offers. The binary takes a date in any
--- ordinary shape as well, which no completion can guess for you.
local days = { "today", "yesterday", "tomorrow" }

vim.api.nvim_create_user_command("Midjournal", function(opts)
  local name, argument = opts.args:match("^(%S*)%s*(.*)$")
  local run = subcommands[name]
  if not run then
    local known = vim.tbl_keys(subcommands)
    table.sort(known)
    return vim.notify(
      ("unknown subcommand `%s`, try one of: %s"):format(name, table.concat(known, ", ")),
      vim.log.levels.ERROR,
      { title = "midjournal" }
    )
  end
  run(argument)
end, {
  desc = "midjournal",
  nargs = "*",
  complete = function(lead, line)
    local candidates = vim.tbl_keys(subcommands)
    if line:match("^%s*Midjournal%s+sync%s") then
      candidates = days
    elseif line:match("^%s*Midjournal%s+%S+%s") then
      return {}
    end

    local matching = vim.tbl_filter(function(name)
      return name:sub(1, #lead) == lead
    end, candidates)
    table.sort(matching)
    return matching
  end,
})

for _, named in ipairs({ "Today", "Yesterday", "Tomorrow" }) do
  vim.api.nvim_create_user_command(named, function()
    require("midjournal").open(named:lower())
  end, { desc = ("Open %s's journal note"):format(named:lower()) })
end
