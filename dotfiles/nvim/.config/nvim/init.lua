-- Vim defaults
vim.g.loaded_netrw = 1
vim.g.loaded_netrwPlugin = 1
vim.g.mapleader = " "
vim.g.maplocalleader = "\\"
vim.opt.number = true
vim.opt.relativenumber = false
vim.opt.wrap = false
vim.opt.tabstop = 2
vim.opt.shiftwidth = 2
vim.opt.expandtab = true
vim.opt.clipboard = "unnamedplus"
vim.opt.ttimeout = true
vim.opt.ttimeoutlen = 10
vim.opt.timeout = false
vim.opt.signcolumn = "yes"
vim.opt.updatetime = 1000 -- pause length before saving while typing
vim.opt.shell = "zsh"
vim.opt.shellcmdflag = "-ic"

-- Plugin manager
local function gh(repo, branch)
  return {
    src = "https://github.com/" .. repo,
    version = branch,
  }
end

vim.api.nvim_create_augroup("NativePackHooks", { clear = true })

vim.api.nvim_create_autocmd("PackChanged", {
  group = "NativePackHooks",
  callback = function(ev)
    local data = ev.data
    if not data or not data.spec or (data.kind ~= "install" and data.kind ~= "update") then
      return
    end

    if data.spec.name == "fff.nvim" then
      vim.cmd.packadd({ data.spec.name, magic = { file = false } })
      local ok, downloader = pcall(require, "fff.download")
      if ok then
        downloader.download_or_build_binary()
      end
      return
    end

    if data.spec.name == "nvim-treesitter" then
      vim.cmd.packadd({ data.spec.name, magic = { file = false } })
      pcall(vim.cmd.TSUpdate)
    end
  end,
})

vim.api.nvim_create_user_command("Update", function()
  vim.pack.update(nil, { force = true })
end, {})

vim.pack.add({
  gh("ccntrq/autoreload.nvim", "master"),
  gh("Pocco81/auto-save.nvim", "main"),
  gh("rachartier/tiny-inline-diagnostic.nvim", "main"),
  gh("folke/flash.nvim", "main"),
  gh("dmtrKovalenko/fff.nvim", "main"),
  gh("nvim-tree/nvim-web-devicons", "master"),
  gh("nvim-tree/nvim-tree.lua", "master"),
  gh("mason-org/mason.nvim", "main"),
  gh("mason-org/mason-lspconfig.nvim", "main"),
  gh("folke/lazydev.nvim", "main"),
  gh("neovim/nvim-lspconfig", "master"),
  gh("rafamadriz/friendly-snippets", "main"),
  gh("Saghen/blink.cmp", "v1"),
  gh("nvim-treesitter/nvim-treesitter", "main"),
  gh("stevearc/conform.nvim", "master"),
  gh("lewis6991/gitsigns.nvim", "main"),
  gh("lewis6991/satellite.nvim", "main"),
  gh("folke/snacks.nvim", "main"),
  gh("folke/which-key.nvim", "main"),
  gh("Julian/lean.nvim", "main"),
}, { confirm = false })

-- Keymaps
vim.keymap.set("n", "<leader>uv", "<cmd>ASToggle<CR>", { desc = "Toggle autosave" })

vim.keymap.set("n", "<leader><leader>", function()
  require("fff").live_grep()
end, { desc = "Search content or files" })

vim.keymap.set({ "n", "x", "o" }, "f", function()
  require("flash").jump()
end, { desc = "Flash" })

vim.keymap.set("n", "<leader>l", function()
  require("nvim-tree.api").tree.toggle()
end, { desc = "Toggle file tree" })

vim.keymap.set("n", "<leader>j", "<cmd>wincmd l<CR>", { desc = "Move to right window" })
vim.keymap.set("n", "<leader>k", "<cmd>wincmd h<CR>", { desc = "Move to left window" })
vim.keymap.set("n", "<leader>x", "<cmd>bdelete!<CR>", { desc = "Close buffer" })
vim.keymap.set("t", "<C-Esc>", [[<C-\><C-n>]], { desc = "Enter normal mode" })

-- Plugin setup
require("gitsigns").setup({
  signcolumn = true,
  current_line_blame = true,
  current_line_blame_opts = {
    delay = 50,
    virt_text_pos = "eol",
  },
})

require("autoreload").setup({})

-- colors/lilas.lua leaves window and float backgrounds transparent, so the
-- terminal's see-through background shows behind the text.
vim.cmd.colorscheme("lilas")

require("auto-save").setup({
  enabled = true,
  debounce_delay = 500,
  execution_message = {
    message = function()
      return "Auto-saved at " .. vim.fn.strftime("%H:%M:%S")
    end,
  },
  write_all_buffers = true,
  -- Typing never leaves insert mode, so save on pauses while typing too.
  trigger_events = { "InsertLeave", "TextChanged", "CursorHoldI" },
})

require("tiny-inline-diagnostic").setup()
vim.diagnostic.config({ virtual_text = false })

require("flash").setup({})

require("nvim-tree").setup({
  -- netrw is disabled above, so there is nothing to take over.
  hijack_netrw = false,
  on_attach = function(bufnr)
    local api = require("nvim-tree.api")
    api.config.mappings.default_on_attach(bufnr)
    -- One click opens a file or folds a folder, instead of a double click.
    vim.keymap.set("n", "<LeftRelease>", api.node.open.edit, { buffer = bufnr, desc = "nvim-tree: Open" })
  end,
  view = {
    side = "right",
    width = "20%",
  },
  actions = {
    open_file = {
      quit_on_open = true,
    },
  },
  update_focused_file = {
    enable = true,
    update_root = { enable = true },
  },
})

-- Mathematics
--
-- Everything in this section applies only to Markdown and LaTeX buffers, and
-- every key sits behind M, so code buffers keep the rest of the config.
-- Outside programs are used only when they are installed: pandoc turns
-- Markdown into LaTeX or PDF, latexmk turns LaTeX into PDF, isympy is the
-- calculator, and the PDF opens in the system's default viewer.

local filetypes = { markdown = true, tex = true }

-- Tree-sitter nodes that hold a formula, in the markdown_inline and latex
-- parsers.
local math_nodes = {
  latex_block = true,
  inline_formula = true,
  displayed_equation = true,
  math_environment = true,
}

local function have(program)
  return vim.fn.executable(program) == 1
end

local function notify(message, level)
  vim.notify(message, level or vim.log.levels.INFO, { title = "Maths" })
end

local function inside_math_node(ignore_injections)
  local ok, node = pcall(vim.treesitter.get_node, { ignore_injections = ignore_injections })
  while ok and node do
    if math_nodes[node:type()] then
      return true
    end
    node = node:parent()
  end
  return false
end

--- Whether the cursor is inside a formula. The parser does not see a formula
--- until its closing $ is typed, so an odd number of $ before the cursor on
--- the line also counts.
local function in_math()
  if inside_math_node(false) or inside_math_node(true) then
    return true
  end
  local col = vim.api.nvim_win_get_cursor(0)[2]
  local before = vim.api.nvim_get_current_line():sub(1, col):gsub("\\%$", "")
  local _, dollars = before:gsub("%$", "")
  return dollars % 2 == 1
end

-- One build at a time per buffer; a save during a build asks for one more.
local builds = {}

local function build_command(buf, target)
  local file = vim.api.nvim_buf_get_name(buf)
  local ft = vim.bo[buf].filetype
  if ft == "markdown" then
    if not have("pandoc") then
      return nil, "pandoc is not installed"
    end
    if target == "pdf" and not have("pdflatex") then
      return nil, "pdflatex is not installed"
    end
    local out = vim.fn.fnamemodify(file, ":r") .. "." .. target
    return { "pandoc", file, "--standalone", "--output", out }
  end
  if target ~= "pdf" then
    return nil, "this file is already LaTeX"
  end
  if not have("latexmk") then
    return nil, "latexmk is not installed"
  end
  return { "latexmk", "-pdf", "-interaction=nonstopmode", "-halt-on-error", file }
end

local function build(buf, target, quiet)
  local state = builds[buf] or {}
  builds[buf] = state
  if state.running then
    state.again = true
    return
  end
  local cmd, problem = build_command(buf, target)
  if not cmd then
    if not quiet then
      notify("Cannot build: " .. problem, vim.log.levels.WARN)
    end
    return
  end
  state.running = true
  local dir = vim.fn.fnamemodify(vim.api.nvim_buf_get_name(buf), ":h")
  vim.system(cmd, { cwd = dir, text = true }, function(result)
    vim.schedule(function()
      state.running = false
      if result.code ~= 0 then
        local output = (result.stderr ~= "" and result.stderr or result.stdout) or ""
        notify(("%s failed:\n%s"):format(cmd[1], vim.trim(output):sub(-1500)), vim.log.levels.ERROR)
      elseif not quiet then
        notify(target:upper() .. " ready")
      end
      if state.again then
        state.again = false
        build(buf, target, true)
      end
    end)
  end)
end

local function open_pdf(buf)
  local pdf = vim.fn.fnamemodify(vim.api.nvim_buf_get_name(buf), ":r") .. ".pdf"
  if vim.fn.filereadable(pdf) == 0 then
    notify("No PDF yet: build it with Mb", vim.log.levels.WARN)
    return
  end
  local _, err = vim.ui.open(pdf)
  if err then
    notify("Cannot open the PDF: " .. err, vim.log.levels.WARN)
  end
end

local function open_calculator()
  if not have("isympy") then
    notify("isympy is not installed", vim.log.levels.WARN)
    return
  end
  vim.cmd("botright vsplit | terminal isympy")
  vim.cmd.startinsert()
end

-- Snacks finds formulas with the LaTeX parser. No package carries a working
-- build of it, so nvim-treesitter builds it once, where its command line is
-- installed.
local function ensure_latex_parser()
  if #vim.api.nvim_get_runtime_file("parser/latex.so", false) > 0 or not have("tree-sitter") then
    return
  end
  local ok, treesitter = pcall(require, "nvim-treesitter")
  if ok then
    treesitter.install({ "latex" })
  end
end

local function attach(buf)
  ensure_latex_parser()
  vim.api.nvim_buf_call(buf, function()
    vim.opt_local.wrap = true
    vim.opt_local.linebreak = true
    vim.opt_local.conceallevel = 2
  end)
  if vim.bo[buf].filetype == "tex" then
    pcall(vim.treesitter.start, buf, "latex")
  end

  vim.b[buf].maths_autobuild = true

  local ok, wk = pcall(require, "which-key")
  if ok then
    wk.add({ { "M", group = "Maths", buffer = buf } })
  end

  local function map(lhs, rhs, desc)
    vim.keymap.set("n", lhs, rhs, { buffer = buf, desc = desc })
  end

  -- M alone stays reachable as MM.
  map("MM", "M", "Middle of the window")
  map("Mb", function()
    build(buf, "pdf")
  end, "Maths: build the PDF")
  map("Mt", function()
    build(buf, "tex")
  end, "Maths: write the .tex")
  map("Mp", function()
    open_pdf(buf)
  end, "Maths: open the PDF")
  map("Ma", function()
    vim.b[buf].maths_autobuild = not vim.b[buf].maths_autobuild
    notify("Build on save " .. (vim.b[buf].maths_autobuild and "on" or "off"))
  end, "Maths: toggle build on save")
  map("Mf", function()
    if Snacks and Snacks.image then
      Snacks.image.hover()
    end
  end, "Maths: show the formula under the cursor")
  map("Mc", open_calculator, "Maths: open the calculator")

  -- A group per buffer, so that setting the filetype again does not build twice.
  vim.api.nvim_create_autocmd("BufWritePost", {
    group = vim.api.nvim_create_augroup("MathsBuild" .. buf, { clear = true }),
    buffer = buf,
    callback = function()
      if vim.b[buf].maths_autobuild then
        build(buf, "pdf", true)
      end
    end,
  })
end

-- Some terminals report their size in cells but not in pixels. Snacks then
-- gives every image a size of zero, so assume a usual cell size instead.
-- vim.g.maths_cell_size = { width, height } in pixels overrides the guess.
local function size_images_without_pixels()
  local ok, terminal = pcall(require, "snacks.image.terminal")
  if not ok then
    return
  end
  local no_pixels = false
  local size = terminal.size
  terminal.size = function()
    local s = size()
    if s.cell_width == 0 or s.cell_height == 0 then
      no_pixels = true
      local cell = vim.g.maths_cell_size or { 10, 20 }
      s.cell_width, s.cell_height = cell[1], cell[2]
      s.width, s.height = s.columns * cell[1], s.rows * cell[2]
      s.scale = math.max(1, cell[1] / 8)
    end
    return s
  end
  -- Such a terminal is usually a program relaying to another window, which
  -- cannot read the image files Snacks names, so send the image itself, as
  -- Snacks does over SSH.
  local detect = terminal.env
  terminal.env = function()
    local found = detect()
    terminal.size()
    if no_pixels then
      found.remote = true
    end
    return found
  end
end

--- Whether the current buffer is a Markdown or LaTeX one and the cursor is
--- inside a formula.
local function in_formula_buffer()
  return filetypes[vim.bo.filetype] == true and in_math()
end

require("blink.cmp").setup({
  keymap = { preset = "enter" },
  appearance = {
    use_nvim_cmp_as_default = true,
    nerd_font_variant = "mono",
  },
  completion = {
    documentation = { auto_show = true },
  },
  sources = {
    default = { "lsp", "path", "snippets", "buffer" },
    per_filetype = {
      markdown = { inherit_defaults = true, "maths" },
      tex = { inherit_defaults = true, "maths" },
    },
    providers = {
      -- The formula shortcuts, offered only inside a formula.
      maths = {
        name = "Maths",
        module = "blink.cmp.sources.snippets",
        score_offset = 10,
        opts = {
          friendly_snippets = false,
          search_paths = { vim.fn.stdpath("config") .. "/snippets-maths" },
        },
        should_show_items = function()
          return in_math()
        end,
      },
      -- Inside a formula, words already in the file would repeat the
      -- formula shortcuts, so they are left out there.
      buffer = {
        should_show_items = function()
          return not in_formula_buffer()
        end,
      },
    },
  },
  fuzzy = {
    implementation = "prefer_rust_with_warning",
    prebuilt_binaries = {
      force_version = "v*",
    },
  },
})

require("conform").setup({})

require("mason").setup({})

require("mason-lspconfig").setup({
  ensure_installed = { "lua_ls", "stylua", "texlab" },
  automatic_enable = false,
})

require("lazydev").setup({
  library = {
    { path = "${3rd}/luv/library", words = { "vim%.uv" } },
  },
})

-- LSP setup
vim.lsp.config("*", {
  capabilities = require("blink.cmp").get_lsp_capabilities(),
})

vim.api.nvim_create_autocmd("LspAttach", {
  group = vim.api.nvim_create_augroup("UserLspConfig", { clear = true }),
  callback = function(ev)
    local opts = { buffer = ev.buf }
    vim.keymap.set("n", "gd", vim.lsp.buf.definition, opts)
    vim.keymap.set("n", "gD", vim.lsp.buf.declaration, opts)
    vim.keymap.set("n", "gk", vim.lsp.buf.hover, opts)
    vim.keymap.set({ "n", "x" }, "<leader>ca", vim.lsp.buf.code_action, { buffer = ev.buf, desc = "Code actions" })
  end,
})

for _, server_name in ipairs(require("mason-lspconfig").get_installed_servers()) do
  local ok, err = pcall(vim.lsp.enable, server_name)
  if not ok then
    vim.notify(("Failed to enable LSP server %s: %s"):format(server_name, err), vim.log.levels.WARN)
  end
end

require("satellite").setup({ winblend = 0 })

require("snacks").setup({
  bigfile = { enabled = true },
  quickfile = { enabled = true },
  indent = { enabled = true },
  words = { enabled = true },
  notifier = { enabled = true },
  image = { enabled = true },
})

-- Lists the keys that can follow a prefix, at the bottom right, only after a
-- pause long enough to show the next key is not known.
require("which-key").setup({
  preset = "helix",
  delay = 2500,
  -- which-key leaves single capital letters alone, so the Maths prefix is
  -- named here. It only triggers where M has mappings, in Markdown and LaTeX.
  triggers = {
    { "<auto>", mode = "nixsotc" },
    { "M", mode = "n" },
  },
})

-- Mathematics, set up once Snacks and which-key are.
size_images_without_pixels()
vim.api.nvim_create_autocmd("FileType", {
  group = vim.api.nvim_create_augroup("Maths", { clear = true }),
  pattern = vim.tbl_keys(filetypes),
  callback = function(ev)
    attach(ev.buf)
  end,
})

-- Lean: lean.nvim starts the Lean server through lake and shows the goal of a
-- proof in its infoview. Its own keys stay off; in Lean buffers, its commands
-- sit behind Ml, next to the other mathematics keys.
vim.api.nvim_create_autocmd("FileType", {
  group = vim.api.nvim_create_augroup("MathsLean", { clear = true }),
  pattern = "lean",
  callback = function(ev)
    local ok, wk = pcall(require, "which-key")
    if ok then
      wk.add({
        { "M", group = "Maths", buffer = ev.buf },
        { "Ml", group = "Lean", buffer = ev.buf },
      })
    end
    local function map(lhs, command, desc)
      vim.keymap.set("n", lhs, "<Cmd>" .. command .. "<CR>", { buffer = ev.buf, desc = desc })
    end
    vim.keymap.set("n", "MM", "M", { buffer = ev.buf, desc = "Middle of the window" })
    map("Mli", "LeanInfoviewToggle", "Lean: show or hide the infoview")
    map("Mlg", "LeanGotoInfoview", "Lean: go to the infoview")
    map("Mlr", "LeanRestartFile", "Lean: restart Lean on this file")
    map("Mls", "LeanInfoviewAcceptSuggestion", "Lean: accept the suggestion")
    map("Mla", "LeanAbbreviationsReverseLookup", "Lean: abbreviation of the symbol")
  end,
})
