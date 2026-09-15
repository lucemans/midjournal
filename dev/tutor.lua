-- The neovim `just tutor` hands to `midjournal tutor` through `-u`, pointed at
-- this checkout rather than at an installed binary and plugin.
local source = debug.getinfo(1, "S").source:sub(2)
local root = vim.fn.fnamemodify(source, ":p:h:h")
local binary = root .. "/cli/target/debug/midjournal"

if vim.fn.executable(binary) == 0 then
  error("build it first: cargo build --manifest-path " .. root .. "/cli/Cargo.toml")
end

vim.opt.runtimepath:prepend(root .. "/nvim")
vim.opt.termguicolors = true
vim.opt.conceallevel = 2
vim.opt.swapfile = false

require("midjournal").setup({ cmd = binary })

-- `midjournal tutor` hands the editor the walkthrough and then today's note.
-- Both need a window: the plugin binds its keys and draws its decorations on
-- `BufWinEnter`, so a note left as a hidden buffer arrives undecorated and with
-- none of the keys the walkthrough asks for. `nested` for the same reason: the
-- split is what fires that event, and an autocmd without it fires nothing.
vim.api.nvim_create_autocmd("VimEnter", {
  once = true,
  nested = true,
  callback = function()
    if vim.fn.argc() ~= 2 then
      return
    end

    local text = vim.api.nvim_get_current_win()
    vim.cmd("leftabove vertical split " .. vim.fn.fnameescape(vim.fn.argv(1)))
    vim.api.nvim_set_current_win(text)
  end,
})
