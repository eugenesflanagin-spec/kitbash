#!/usr/bin/env python3
# kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
"""Check every `kitbash …` command written in a Markdown file against the real CLI.

usage: check-guide-commands.py [FILE.md …] [--kitbash PATH]
       (default: docs/USER-GUIDE.md and README.md next to this script; kitbash from PATH)

It walks `kitbash --help` recursively, then for every `kitbash <words…>` in the files checks that each subcommand
exists and that every `--flag` belongs to that command (or to a parent that declares it, like drirc's --drirc).
Prints each mismatch with its file:line and exits 1 if there is any.
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def run_help(exe, path):
    return subprocess.run([exe, *path, "--help"], capture_output=True, text=True).stdout


def parse(text):
    subs, flags, in_cmds = [], set(), False
    for line in text.splitlines():
        if line.startswith("Commands:"):
            in_cmds = True
            continue
        if in_cmds:
            if not line.strip():
                in_cmds = False
                continue
            name = line.split()[0]
            if name != "help":
                subs.append(name)
            continue
        m = re.match(r"\s+(?:-(\w), )?--([a-z0-9-]+)", line)
        if m:
            flags.add("--" + m.group(2))
            if m.group(1):
                flags.add("-" + m.group(1))
            # clap's visible aliases: "[aliases: --rr]" (or "[alias: --rr]")
            for a in re.findall(r"\[alias(?:es)?: ([^\]]+)\]", line):
                flags.update(x.strip() for x in a.split(",") if x.strip().startswith("-"))
    return subs, flags


def tree(exe):
    nodes = {}

    def walk(path):
        subs, flags = parse(run_help(exe, path))
        nodes[tuple(path)] = (subs, flags)
        for s in subs:
            walk(path + [s])

    walk([])
    return nodes


# `kitbash` as a command word: not part of a path, file name or another word
CMD = re.compile(r"(?<![\w/.~-])kitbash((?:[ \t]+[^\s|;&#`)'\"<>]+)*)")
STOP = re.compile(r"\s(?:\||;|&&|#)")


def check_file(nodes, path):
    errors, seen, fenced = [], 0, False
    for no, line in enumerate(open(path, encoding="utf-8"), 1):
        if line.lstrip().startswith("```"):
            fenced = not fenced
            continue
        # only code is checked: a whole line inside a fenced block, else the `backtick` spans of a prose line
        chunks = [line] if fenced else re.findall(r"`([^`]+)`", line)
        for m in (m for c in chunks for m in CMD.finditer(c)):
            rest = STOP.split(" " + m.group(1))[0].split()
            if not rest:
                continue
            first = rest[0]
            # prose like "kitbash is", "kitbash 0.3.0", "kitbash's"; real commands start with a known word
            if first not in nodes[()][0] and not first.startswith("-"):
                continue
            seen += 1
            node, i, inherited = (), 0, set(nodes[()][1])
            while i < len(rest) and (node + (rest[i],)) in nodes:
                node = node + (rest[i],)
                inherited |= nodes[node][1]
                i += 1
            subs, _ = nodes[node]
            # a bare group name (`kitbash pack`) is a mention, not a command
            if subs and i < len(rest) and not rest[i].startswith("-"):
                nxt = rest[i]
                if nxt not in ("…", "...") and not nxt.startswith(("<", "[")) and nxt.upper() != nxt:
                    errors.append(f"{path}:{no}: `kitbash {' '.join(node)}` has no subcommand {nxt!r} (has: {', '.join(subs)})")
            for tok in rest[i:]:
                if tok.startswith("--"):
                    flag = tok.split("=")[0].rstrip(".,:")
                    if flag not in inherited and flag != "--help":
                        errors.append(f"{path}:{no}: `kitbash {' '.join(node)}` has no option {flag}")
    return errors, seen


def main():
    args = sys.argv[1:]
    exe = "kitbash"
    if "--kitbash" in args:
        k = args.index("--kitbash")
        exe = args[k + 1]
        del args[k:k + 2]
    files = args or [os.path.join(HERE, "USER-GUIDE.md"), os.path.join(HERE, "..", "README.md")]
    nodes = tree(exe)
    total_err, total = [], 0
    for f in files:
        e, n = check_file(nodes, f)
        total_err += e
        total += n
    for e in total_err:
        print(e)
    print(f"{total} kitbash command(s) checked in {len(files)} file(s) against {len(nodes)} help pages: "
          f"{len(total_err)} mismatch(es)")
    sys.exit(1 if total_err else 0)


if __name__ == "__main__":
    main()
