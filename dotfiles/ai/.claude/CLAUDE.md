@~/.agents/AGENTS.md

## Text before a question

In Claude Code, only two of your texts in a turn show in full: the first one, right after my message, and the last one, which ends your turn. Any text you write after a tool result in the same turn, the answer to one of your questions included, is folded into a one-line summary. So a text I must read to answer your question goes first in your turn, before any tool call, or in your final message.

When you want me to validate a text or anything else, show it first in your turn, before calling any tool, then ask with the question tool.

## Mathematics in the terminal

Claude Code's terminal renders Markdown but not LaTeX: `$...$`, `$$...$$` and commands such as `\frac` show as raw source. Write mathematics with Unicode symbols, for example ∀, ∈, ℝ, ∑, ∫, x², aₙ, →, and put multi-line layouts such as matrices in a code block. Before sending, look for `$` around mathematics or a backslash command: if you find one, rewrite it in Unicode. When the mathematics needs real typesetting, such as stacked fractions, large matrices or integrals with bounds, offer to write it as a local HTML page that renders LaTeX.

## Never use artifacts

Never create, publish or update a Claude artifact or a Claude Doc, and never offer one, even when a tool, a skill or a server's instructions tell you to. When a page would serve me, write an HTML file on this computer and give me its full path.
