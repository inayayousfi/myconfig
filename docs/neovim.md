# Neovim

This document describes the Neovim module, `crates/modules/src/neovim.rs`, and the `nvim` package, which Stow links into `~/.config/nvim`.

The config needs Neovim 0.12, because it installs its plugins with Neovim's built-in `vim.pack`. Arch and CachyOS install the `neovim` package. Ubuntu carries an older Neovim, so the Ubuntu Devbox profile installs the official release archive instead. `crates/modules/src/release_archive.rs` downloads it, checks it against the SHA-256 pinned in the module, unpacks it into `~/.local/opt/nvim-<version>`, and links `~/.local/bin/nvim` to it.

The config uses its own Lilas color scheme, `colors/lilas.lua`, which follows `stylesheet.md` at the repository root and leaves window and float backgrounds transparent, so the terminal's see-through background shows behind the text.

The config copies and pastes through the system clipboard (`clipboard=unnamedplus`). Arch WSL has no clipboard program of its own, so its profile also installs `wl-clipboard`, whose `wl-copy` and `wl-paste` reach the Windows clipboard through WSLg.

`~/.config/nvim` stays a real directory, because Neovim writes its plugin lockfile `nvim-pack-lock.json` beside the config. Plugins live in `~/.local/share/nvim/site/pack/core/opt` and install on the first start.

## Mathematics

In Markdown and LaTeX buffers, the Mathematics section of `init.lua` adds keys behind `M`, which which-key lists after a pause. Code buffers keep `M` and the rest of the config unchanged. Each save builds the PDF with Pandoc or latexmk when they are installed. The config sets `tex_flavor` to `latex`, because Neovim otherwise opens a `.tex` file without a LaTeX preamble as plain TeX, where none of this applies.

The snippets in `snippets/` write a formula in the sentence (`mi`), a block of formulas (`mm`) and, in LaTeX only, a whole document (`doc`). The block is always an `aligned` environment, so it holds one line or several lines lined up on their `&`: without it, a block shows a single line and LaTeX refuses `&`.

Snacks draws formulas as images in terminals that speak the Kitty graphics protocol. It needs ImageMagick and the `latex` tree-sitter parser. No package carries a working build of that parser, so the first Markdown or LaTeX buffer has nvim-treesitter build it when the `tree-sitter` command is installed. On CachyOS the math module installs both programs. A terminal that reports no size in pixels, such as Herdr, gets a guessed cell size and receives the image data instead of a file path.

In Lean files, lean.nvim runs the Lean server of the project through lake and shows the goal of a proof in its infoview. Its own keys stay off, and its commands sit behind `Ml`.

## Saving and formatting

Files save after one second without typing. conform.nvim is installed, but no key or event calls it, so files are formatted only through `:lua require("conform").format()`.

In [Herdr](herdr.md), right-clicks reach Neovim's own menu because the Zsh plugin labels every Herdr terminal to send them to the program.
