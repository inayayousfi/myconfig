-- Writing mathematics in Markdown and LaTeX buffers.
--
-- Everything here applies only to markdown and tex buffers, and every key
-- sits behind M, so code buffers keep the usual config. Outside programs are
-- used only when they are installed: pandoc turns Markdown into LaTeX or PDF,
-- latexmk turns LaTeX into PDF, isympy is the calculator, and the PDF opens
-- in the system's default viewer.

local M = {}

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
function M.in_math()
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

function M.setup()
  size_images_without_pixels()
  vim.api.nvim_create_autocmd("FileType", {
    group = vim.api.nvim_create_augroup("Maths", { clear = true }),
    pattern = vim.tbl_keys(filetypes),
    callback = function(ev)
      attach(ev.buf)
    end,
  })
end

--- Whether the current buffer is a Markdown or LaTeX one and the cursor is
--- inside a formula.
function M.in_formula_buffer()
  return filetypes[vim.bo.filetype] == true and M.in_math()
end

--- Completion source for blink.cmp: the formula shortcuts, offered only
--- inside a formula.
function M.blink_provider()
  return {
    name = "Maths",
    module = "blink.cmp.sources.snippets",
    score_offset = 10,
    opts = {
      friendly_snippets = false,
      search_paths = { vim.fn.stdpath("config") .. "/snippets-maths" },
    },
    should_show_items = function()
      return M.in_math()
    end,
  }
end

return M
