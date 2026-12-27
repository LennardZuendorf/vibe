#!/usr/bin/env python3
"""Stands in for vibe, vibe-flow, vibe-spec and claude inside one eval run.

It runs the real program with the right HOME and logs the call. Python, not shell:
a quoting bug in a shell stub once spoiled 19 runs.
"""
import json
import os
import subprocess
import sys
from pathlib import Path

name, args = Path(sys.argv[0]).name, sys.argv[1:]
cfg = json.loads(Path(sys.argv[0]).with_name("shim.json").read_text())
model_call = name == "claude" and "-p" in args  # the nested reviewer: only this needs the login
env = dict(os.environ, HOME=cfg["login_home" if model_call else "home"])
if args[:2] == ["spec", "mcp"] and "--stdio" in args:  # a stdio server answers while it runs: nothing to hold back or log
    os.execve(cfg["real"][name], [cfg["real"][name], *args], env)
done = subprocess.run([cfg["real"][name], *args], env=env, stdout=subprocess.PIPE)
sys.stdout.buffer.write(done.stdout)
sys.stdout.flush()
row = {"cmd": name, "args": args, "rc": done.returncode % 256, "out": len(done.stdout.strip())}
if model_call:
    try:
        row["cost"] = json.loads(done.stdout)["total_cost_usd"]
    except (ValueError, KeyError, TypeError):
        pass
with open(cfg["log"], "a") as log:
    log.write(json.dumps(row) + "\n")
sys.exit(row["rc"])
