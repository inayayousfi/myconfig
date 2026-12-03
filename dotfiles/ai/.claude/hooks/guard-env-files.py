#!/usr/bin/env python3
"""PreToolUse hook on Bash: refuse a command that would print the values of a
.env file (local or through ssh), so secrets never reach a session's output.

Only a .env path given as an argument to a program that prints files counts;
the name written inside other text (an echo, a commit message) does not.
Reading key names only stays allowed."""
import json, re, shlex, sys

ENV_NAME = re.compile(r"(\.env(\.[\w-]+)?|\w\.env)$", re.I)
NOT_SECRET = re.compile(r"\.(example|sample|template|dist)$", re.I)
ENV_IN_CODE = re.compile(r"(?<![\w.-])(\.env(\.[\w-]+)?|[\w-]+\.env)(?![\w-])", re.I)

PRINTERS = {"cat", "tac", "less", "more", "head", "tail", "bat", "batcat", "nl", "type",
            "get-content", "gc", "grep", "egrep", "fgrep", "rg", "ag", "select-string", "sls",
            "sed", "awk", "gawk", "strings", "xxd", "od", "hexdump", "jq", "yq", "diff",
            "cmp", "base64", "vi", "vim", "nvim", "nano", "code", "column", "sort", "uniq",
            "cut", "tr", "paste", "rev", "fold", "iconv", "envsubst"}
INTERPRETERS = {"python", "python3", "perl", "ruby", "node", "php", "pwsh", "powershell"}
PREFIXES = {"sudo", "nice", "ionice", "timeout", "env", "time", "command", "exec", "nohup",
            "stdbuf", "taskset", "uv", "run", "xargs"}
DUMPS = {"env", "printenv", "set", "export"}
KEYS_ONLY = re.compile(
    r"\bcut\s+(-d\s*['\"]?=['\"]?\s+-f\s*1|-f\s*1\s+-d\s*['\"]?=['\"]?)(\s|$)"
    r"|\bsed\s+(-E\s+)?['\"]s/=\.\*//g?['\"]"
    r"|-replace\s+['\"]=\.\*['\"]"
    r"|\bgrep\s+-[a-zA-Z]*[cqlL][a-zA-Z]*\b"
    r"|\bgrep\s+-o[a-zA-Z]*\s+['\"]\^\[[^\]]*\][*+]=?['\"]"
    r"|\bawk\s+-F\s*['\"]?=['\"]?\s+['\"]\{\s*print\s+\$1\s*\}['\"]"
    r"|\(\$_\s*-split\s*['\"]=['\"]\)\[0\]",
    re.I)

def tokens(text):
    lex = shlex.shlex(text, posix=True, punctuation_chars=";&|()<>\n")
    lex.whitespace_split = True
    lex.commenters = ""
    try:
        return list(lex)
    except ValueError:
        return text.split()

def program(words):
    i = 0
    while i < len(words):
        w = words[i]
        name = w.rsplit("/", 1)[-1].lower()
        if "=" in w and not w.startswith("-") and i == 0 or (re.match(r"^\w+=", w) and name not in PRINTERS):
            i += 1; continue
        if name in PREFIXES or w.startswith("-") or re.fullmatch(r"[\d.]+[smhd]?|[\d,-]+", w):
            i += 1; continue
        return name, words[i + 1:]
    return None, []

def offending(text, depth=0):
    found = []
    words = tokens(text)
    segment, segments = [], []
    for w in words + [";"]:
        if w and set(w) <= set(";&|()<>\n"):
            if segment: segments.append(segment)
            segment = []
        else:
            segment.append(w)
    dumps = any(s[0].rsplit("/", 1)[-1].lower() in DUMPS and len(s) == 1 for s in segments)
    for s in segments:
        name, args = program(s)
        if name is None:
            continue
        for a in args:
            if depth < 2 and " " in a.strip() and name in {"ssh", "bash", "sh", "zsh", "pwsh", "powershell", "-c"} | {"ssh"}:
                found += offending(a, depth + 1)
        if name == "ssh":
            continue
        paths = [a for a in args if ENV_NAME.search(a) and not NOT_SECRET.search(a)]
        if name in PRINTERS and paths:
            found += paths
        elif name in INTERPRETERS:
            for a in args:
                found += [m.group(0) for m in ENV_IN_CODE.finditer(a) if not NOT_SECRET.search(m.group(0))]
        elif name in {"source", "."} and paths and dumps:
            found += paths
    return found

cmd = json.load(sys.stdin).get("tool_input", {}).get("command", "")
names = offending(cmd)
if names and not KEYS_ONLY.search(cmd):
    reason = (
        f"Refused: this command may print the values of {', '.join(sorted(set(names)))}, "
        "which hold secrets. Read only the key names, for example "
        "`cut -d= -f1 FILE`, `sed 's/=.*//' FILE`, or in PowerShell "
        "`Get-Content FILE | ForEach-Object { ($_ -split '=')[0] }`; "
        "test a key with `grep -c '^KEY=' FILE`. Pass a value to a program through the "
        "environment, never through output."
    )
    print(json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse",
          "permissionDecision": "deny", "permissionDecisionReason": reason}}))
sys.exit(0)
