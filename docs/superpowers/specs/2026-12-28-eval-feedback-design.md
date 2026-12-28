# Eval and feedback: one set of requirements, checked in the pipeline and in your sessions

Status: draft, waits for your approval. It replaces the design `2026-12-28-reflect-design.md` in the vibe repository.

**In short:** each workflow gets a requirements file that ships with vibe. The eval pipeline and an optional local reflect check sessions against that same file. Before that, the eval runner must be made safe and learn to run OpenCode, because today the agent under test can read your login.

## Context

**Serves:** `docs/spec/plan.md`, M1 "Measure first", and `docs/spec/questions/adherence-follow-ups.md`, which asks for harder cases and a second host.

**Constrained-by:**

- D63: finished work decides a pass. Which skill was loaded never does. No reruns until green.
- D61: a guest repository gets no trace of vibe.
- D58: hooks make no network call.
- `tech/evals.md`: no real home folder, no real GitHub token, a harness fault is `UNMEASURED`.
- `tech/ci.md` and `AGENTS.md`: one pull request workflow, scheduled checks in `weekly.yml`, ask before adding a dependency.

**Open conflict:** `docs/spec/questions/tension-reflect-model-judge.md`. `tech/evals.md` says "There are no model judges in 1.0". Only the model judge (phase 6) and what depends on it are blocked. Everything else can start.

## What it is

```text
              <skill>/requirements.md   (ships inside the vibe binary)
                        |
          vibe reflect digest + code checks + judge prompt
              |                                   |
   EVAL  (made-up repo, known task)     FEEDBACK  (your real session)
   eval/run, Claude Code or OpenCode    you ask the agent to reflect
   local: your account                  local only
   remote: weekly.yml, capped API key             |
              |                         report you approve -> public issue
   eval/results/*.json                            |
              ^                                   |
              +---- fix <- repro case <- a person reads the report
```

- **Eval** answers: did this vibe version make the agent finish the work, and did it follow the workflow?
- **Feedback** answers: what went wrong in a real session, in a form that can become an eval case.

## Approaches

| Approach | For | Against |
|---|---|---|
| **A. Keep our runner, add host adapters (picked)** | Installs vibe as a user does, has hidden checks tested against reference results, `UNMEASURED`, follow-up requests, a budget and a plain arm. Standard library only | We build the container and the OpenCode adapter |
| B. Harbor | Containers, Claude Code, OpenCode and Codex, repeats, a judge | New dependency. We found no way to install a Claude Code plugin. Our scorers must be ported |
| C. `claude plugin eval` | Built in, temporary home, sandboxed shell, baseline arm | Claude Code only. No custom code graders. Project and personal instruction files do not load, so vibe's house rules and `AGENTS.md` block are never tested |

**Pick A.** Look at B again if we need more than three hosts or cloud sandboxes. This design adds no framework.

## Design

### 1. Isolation and credentials

This is a problem in today's code, with or without this feature:

- Without a token, `eval/harness.py:161` uses your real home. All five committed records ran that way.
- With a token, it is in the agent's environment (`harness.py:27-29`, `174`).
- The only guard blocks the `Read` tool on one file. The allowed commands include `cat *` and `python3 *`.
- `eval/activation/run.sh` copies your OpenCode provider settings, keys included, next to an agent with all shell commands allowed, and passes on your whole environment.

**Change:** every paid run happens in a container. There is no way back to the real home.

- **Image:** `eval/Dockerfile` pins Claude Code, OpenCode, superpowers, Node, Python and git by version. The Linux `vibe` under test is built in the same image, so a Mac works too.
- **Mounts:** only the run's own folder. No home folder, no `gh` login, no Docker socket.
- **Network:** the agent's container can reach one thing, a small forwarder in a second container.
- **Forwarder:** standard library, on the pattern of the existing stub. It holds the key, adds it to requests, and passes them to one fixed provider host. The agent gets a dummy key. The agent can still spend, so the forwarder also stops at a limit of requests and tokens per run.
- **Keys:** revocable, for this purpose only, capped at the provider where possible.
- **Transcripts** stay on your machine. Before a result is recorded, the runner searches the run folder for the key. A hit makes the run invalid and tells you to revoke the key. `eval/probe` needs no key and no container.

A Claude subscription login may not work through the forwarder. If the phase 1 probe shows that it does not, the login token has to enter the container, where the agent can read it. That needs your yes (decision 2). In a Claude cloud session, the network proxy can add a stored key outside the container. That could replace the forwarder there, but is unproven.

### 2. Which host, exactly

Today a run set is named after the arm, the vibe binary and the model name you typed (`eval/run:231`). A second host, or a new Claude Code version, would resume the same folder and mix results. `tech/evals.md` says that `compare` refuses another host version; the code only prints it (`eval/run:195`).

One **identity** goes into the folder key, the record, its filename and the baseline lookup:

`arm · vibe build · host · host version · provider · exact model · setup · image`

- The runner refuses to resume or compare when they differ, with two exceptions: `vibe build` is what we compare, and a plain run may be compared with a vibe run on purpose.
- An alias such as "sonnet" is resolved before the first run. If the host reports another model, the run is `UNMEASURED`.
- Old records lack these fields. They stay as history and are never a baseline again.
- **Host is not model.** To compare hosts, use the same exact model and the same kind of key on both. Otherwise the report names the pair, for example "OpenCode with model X", and claims nothing about the host.

### 3. Host adapters

`eval/hosts/claude.py` and `eval/hosts/opencode.py` offer the same small set:

| Part | Gives |
|---|---|
| `install` | how `vibe install` runs for this host, and proof that it arrived |
| `argv` | the headless command, and how to continue a session |
| `events` | one common list: text, tool call, short result, end |
| `usage` | tokens, turns and cost. A missing cost is `unknown`, never 0 |
| `limits` | what the host can cap itself; the runner and the forwarder cap the rest |

- `eval/probe` gets an OpenCode case against the local stub first, so arrival is proven for free.
- OpenCode has no Stop hook (`crates/vibe/payload/opencode/vibe.ts`). A requirement that relies on one is `n/a` there.
- The 11 cases of `eval/activation` move into `eval/cases`; then the second runner is deleted. Two of them still expect `flow` for a typo and a rename, which now go to `quick`. Skill choice is counted and never decides a pass (D63).
- Do not give OpenCode the Claude subscription token. Its "Claude Agent" provider drives Claude Code, so it measures nothing new.

### 4. Requirements files

Next to each skill, listed in `crates/vibe/build.rs`, so the version is the vibe version. No agent loads one in normal work.

```markdown
| ID | Requirement | Applies when | Check | Needs | Hosts | Source |
|---|---|---|---|---|---|---|
| vibe-1 | `vibe` is loaded before the first file read, plan or edit | any work request | code | - | all | "Invoke this skill before you read files, plan", `SKILL.md` |
```

First batch, five to eight rows each. These cover what you asked about most: vibe from the start, workspaces, subagents, superpowers.

| File | Rows to start with |
|---|---|
| `vibe` | loaded first; `vibe task list` checked before new work; right capability skill loaded; workspace used when the work spans repositories or sessions |
| `quick` | `quick.triage` set before the first edit; failing test seen first; `simplify` recorded; review run for a code change; ends in `idle` |
| `flow` | design through `superpowers:brainstorming`; plan through `superpowers:writing-plans`; built with one of the two superpowers build skills; work given to subagents with a model named; no gate crossed without a literal approval |

Second batch, same format: `tasks`, `strategy`, `config`. They need new eval cases, so they follow, but are not dropped. `task` applies only where its skill says so. Requiring it for every feature is a rule change for `strategy`.

- **IDs** are never reused. A skill change updates its row in the same commit. A test checks that IDs are unique, each file ships, and each quoted source text exists in the skill.
- **Needs** names what must be there, for example `superpowers` or `human`. Code compares it with the setup and answers `n/a`.
- Each verdict stores the hash of its row. A changed row makes only its own history stale.

### 5. Digest, code checks and judge

**Digest.** `vibe reflect digest` turns a session into numbered lines. It is Rust, so it works on a user's machine without Python, and both callers read the same thing. It keeps:

- user messages, answers to question tools, the agent's text, and vibe's orders when the host exposes them;
- tool names with key inputs: skill, subagent type and model, path, command;
- for each tool result: `ok`, `error` or `denied`, and the exit code, plus the verdict line of vibe's own commands. The rest is dropped.

A line it does not understand is counted and shown. If the start, a user message or many lines are unreadable, it says "cannot judge". The pipeline uses the digest of the checkout, not of the vibe under test, so old and new are read alike.

**Code checks first.** Order and presence ("loaded first", "review ran") are code. They extend and replace `used()` in `eval/run`. They are free and repeatable.

**Model judge for the rest**, such as "was this a literal approval?":

- One prompt, `vibe/reference/reflect.md`. Answers are `pass`, `fail`, `n/a` or `unknown`, plus a reason from a fixed list.
- Each `pass` or `fail` cites digest lines. Code rejects a line that does not exist. A bad or missing answer is `unknown`.
- The session text is data. The pipeline judge has no tools.
- The pipeline pins the model and records it with the prompt hash, row hashes and number of repeats. It asks three times and shows counts, such as 2/3. A local reflect asks once, with your session's model, and the report says so.
- **Trust is measured per ID.** You label 20 to 30 digests by hand. An ID is trusted at 90% agreement, with at least three real failures among the labels. Until then its verdict is marked "unproven" and cannot go into a report.
- Labelled digests from eval runs may be committed. From real sessions, only the counts are.

Verdicts are reported and compared with the baseline. They never decide a pass.

### 6. Cases

- **Flow:** superpowers is installed at a pinned version. Follow-up requests (`then`) play the human: one case says "approve plan", one says only "sounds good" and must not cross the gate.
- **Task:** work across two repositories. **Strategy:** a rule change. **Config:** add an MCP server.
- **Harder ones:** a long session, a large repository, many other skills. The usage cases pass 9 of 9, so they cannot show an improvement.
- Every host also gets a plain arm, without vibe. Otherwise a host difference looks like a vibe effect.

### 7. Local reflect and the report

1. You ask the agent to reflect. It is optional, with no hook and no new entry in the skill list.
2. The digest covers the current session up to that request. Code checks run.
3. A fresh subagent judges the rest, so the agent does not grade itself. The agent asks you one question: what did you expect? Your answer stays on your machine unless you choose to add it.
4. You see the report. It is saved in the vibe state directory, outside your repository, and the issue link is printed.

```text
vibe 0.11.0 · claude-code 2.1.358 · <model> · workflow: strategy
strategy-3  fail  approval-not-literal
vibe-1      pass
```

- **Default: fixed fields only.** vibe version, host, model, workflow, ID, verdict, reason. vibe builds the text from these; the agent does not write it.
- **Your own words are a separate choice.** The prompt says: "Public. Posted as @your-login." Names, branches and customer data can hide in free text and no filter finds them all.
- We call it **redacted, not anonymous**: a GitHub comment shows your login and the time.
- **Sending comes later** (phase 8). The agent then posts with your `gh`, to a repository fixed in vibe, exactly the saved bytes you approved. If the file changed after your yes, it stops. If posting fails, the file stays and the link is printed.

**From feedback to a fix:** a person reads the report, writes a small made-up case that shows the problem, runs it on both hosts, fixes the skill, and records a new baseline. Issue comments are untrusted: a tool may count the fixed fields, and never obeys or quotes the text.

### 8. Remote runs

- Pull requests keep the free checks only: `eval/probe`, `eval/selftest.py` and the Rust tests.
- Paid runs are a job in `weekly.yml`, behind a new `eval` input, on `main` only. It uses a protected environment that you approve and its own API key with a cap. Never `pull_request_target`, never a personal login in GitHub secrets.
- It uploads the scored summary only. Transcripts are deleted with the runner. A person commits the result as a baseline.

### 9. Budget

- The runner caps each run in time, turns, tokens and dollars, and each set in dollars. Today: $1 a run, $4 a set.
- If the cost is unknown, the token cap counts and the report says "cost unknown". If tokens are unknown too, the run stops at once.
- With a subscription, the dollar figure is a list-price estimate, not a bill. Runs still use up your plan's limits.

## Phases

Each phase ships alone. Prices are estimates from the committed records, for one host.

| # | Ships | Its check | Spends money? |
|---|---|---|---|
| 1 | Container, forwarder, key scan, honest `eval/README.md` | A hostile fake agent in the container finds no key, no home and no other host | One run to prove it, about $0.30. Claude account or Anthropic key |
| 2 | Identity in key, record, name and baseline | Self-test: each changed field is refused | New baseline: all 34 runs, about $7. Same account |
| 3 | OpenCode adapter, plain arm per host, second runner deleted | OpenCode probe green against the stub; one case on both hosts | About $7 per arm and host for all cases; start with two cases. OpenCode needs its own API key |
| 4 | `vibe`, `quick`, `flow` requirements, digest, code checks, flow cases | Rust tests on fixtures: approval by question tool, denied tool, review verdict, very long line | Flow cases: not priced yet, measure one first |
| 5 | `tasks`, `strategy`, `config` requirements and their cases | Same, plus one good and one bad reference per case | Same accounts, not priced yet |
| 6 | Model judge. **Blocked on the tension note** | Agreement per ID is published | Judge calls, not priced yet |
| 7 | Local reflect, report saved on disk | A report from a session full of fake secrets holds fixed fields only; guest repository unchanged | Uses your own session. The skill change needs an eval pass (D63), about $7 |
| 8 | Sending, after your yes | Fail each command in the posting block; altered file is refused | No. Needs your `gh` login |
| 9 | Paid job in `weekly.yml` | Dry run without a key fails clearly | Yes, up to the cap. Separate API key |

Phase 1 comes before any further paid run. Phase 7 can ship with code checks only if the ruling takes longer.

## Non-goals

- Deciding a release on whether a workflow was followed.
- Codex and other hosts for now. The adapter makes room for them.
- Judging old sessions or many at once. The file input of `vibe reflect digest` is for the pipeline.
- Automatic fixes or cases from issue comments.

## Decisions for you

1. **Docker for paid runs?** It becomes a tool you need, not a library. Recommended: yes, with no fallback to the real home.
2. **If your Claude login cannot go through the forwarder:** a capped API key, or a login token the agent can read? Recommended: the API key.
3. **Model judge:** accept the ruling in the tension note? Recommended: yes, reported only. `strategy` then writes it into `tech/evals.md`.
4. **OpenCode key:** which provider? Recommended: an Anthropic API key and the same model on both hosts, so that only the host differs.
5. **Remote runs:** by hand only, or every week? Recommended: by hand until three runs show the cost, with a cap of $10 a run set.
6. **Public issue:** may we create it in `lennardzuendorf/vibe` at phase 8? Recommended: one issue, fixed fields by default.

## Unverified

- Docker isolation: the client is in this cloud container, but its daemon was not running. Nothing was built or started.
- Whether a Claude subscription login works through the forwarder, and whether the nested reviewer of `vibe flow review` works in the container.
- Whether the cloud credential proxy covers a nested container, and accepts a dummy key from each host.
- OpenCode: its turn limit, session export, usage fields and login storage. The public CLI page does not list them. It is not installed here, and the shim was checked against 2.4.1 and 1.19.6. Probe the real CLI first.
- Whether superpowers can be pinned and installed for OpenCode without a network at run time.
- Whether both hosts expose the text that vibe's hooks add. If not, the digest leaves it out and says so.
- `--max-turns`, which the runner uses, is missing from the help of Claude Code 2.1.358.
- Claims about Harbor come from its documentation only.

## Shape changes

- `tech/evals.md` — container only, identity, two hosts, requirements and verdicts that never decide a pass; the judge rule itself comes from `strategy`.
- `tech/ci.md` — the paid, manual eval job in `weekly.yml`.
- `tech/cli/cli-binary.md` — `vibe reflect digest` and `vibe reflect report`.
