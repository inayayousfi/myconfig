---
name: useful-shell
description: Use before running shell commands of some weight, for example a command that runs long, in the background or on another machine, that waits, polls or follows a log, that stops processes, that may print a lot, that touches a file of secrets such as a `.env`, or whose result the work will rely on. Also use it before ending a task that started processes or created temporary files.
---

# useful-shell

Use the shell so that every command is useful, prints only what you need, does nothing beyond what you meant, and gives a result you read correctly. Each of these aims prevents a failure that costs you, the user or other people. A command that gives no result is useless, for example a wait that never ends, which also stalls you without saying why. You see the work only through what commands print, so output larger than you need hides the line that matters among the others, and it stays in the session. A side effect nobody asked for changes the user's machine or data, or reaches other people. A result read wrong makes you act on something false, for example a failure taken for success because you did not read the exit code, or a partial output read as the whole.

Every rule in this skill applies one of these aims, so decide a case it does not name by the same aims.

Background tasks inside Herdr follow the herdr skill, and what a machine offers is in the environment skill.

## Every wait has an end

A wait that never ends gives no result, so give every wait an end. Prefer the end your harness already reports. When your tool runs a command in the background and tells you when it exits, start the long command that way and wait for that notice, instead of writing a loop that checks on it.

When you must write a wait, wait on the process itself, by its process ID. Keep the ID from the moment you start it (`$!` after `&`), then wait with `wait PID`, or with `while kill -0 PID 2>/dev/null; do sleep 10; done` when it is not your shell's child, over SSH included. A process ID ends the wait when the process ends, whatever it printed.

Put every wait under a time limit, for example `timeout 30m sh -c 'while kill -0 PID 2>/dev/null; do sleep 10; done'`, because the process you wait on can hang without ever ending.

A loop on a condition, such as a line appearing in a log or a count reaching a value, also stops when the process that should bring the condition is gone, because the condition stays false forever when that process has crashed. Read a log with `tail -n` or `grep` at the moments you need it, never with `tail -f`, which follows the file forever.

To test a wait, name the two things that end it: the event you wait for, and the time limit. If you cannot name both, add the missing one before you start it.

## A command that outlives its time is looked at

A command meant to be short can hang too, for example git waiting on a lock, and a hung command gives no result while it keeps holding memory and processors. So put a time limit on a short command as well, for example `timeout 60 git status`. When your tool moves a command to the background because it outlived the time it was given, you did not mean to run it there: read its output at once, then either wait for it on purpose, with the two ends a wait needs, or find why it hangs and stop it.

To test it, before ending a step, list the background tasks you started that still run, and name for each the result you are waiting for. Stop every one you cannot name a result for.

## Name a process so the search cannot find itself

Find a process by the ID you kept, or by a pattern that cannot match the search itself, so that a command does not wait on or stop the shell that runs it. A search over command lines, such as `pgrep -f` or `pkill -f`, also sees the command line of the shell that runs the search, so a loop can wait on itself and a `pkill` can kill your own SSH command. When you kept no ID, match the exact program name with `pgrep -x`, or write the pattern so that its own text does not match it, for example `pgrep -f '[w]pt noise'`. Before a `pkill`, run `pgrep -a` with the same options and pattern, and read what it would stop.

Stop a process by the ID you kept when you started it, or with the tool that started it, such as your harness's stop command or `systemctl stop`. To stop a whole group, start it with `setsid` and stop that group. Before a `kill`, print the command line of each ID it will receive, and read it before you send the signal.

## Send a script over SSH as a file

Send a script of more than one line as a file on standard input, for example `ssh HOST 'bash -s' < script.sh`, instead of one command quoted inside another. Each shell on the way removes a layer of quotes, so a nested command often runs something other than what you wrote. Windows hosts have their own rules for this, recorded in `~/environment.md`.

## Secrets stay out of the session

Read a file of secrets, such as a `.env`, without printing its values, because everything a command prints enters the session and is kept there. To learn what it holds, read its key names only, for example with `cut -d= -f1 .env`, or in PowerShell `Get-Content .env | ForEach-Object { ($_ -split '=')[0] }`. To check that one key is set, count it with `grep -c '^KEY=' .env`. To use a value, let the program read the file itself, for example through an option it offers for that, so the value never appears in a command you write.

## Remove what you started or created

Before you finish, stop and remove what you started or created, for example background samplers and watchers, temporary files and test servers. Anything left keeps using the machine and confuses the next agent who finds it, so check with the process IDs you kept that none is left.
