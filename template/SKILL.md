---
name: __SKILL_NAME__
description: "Write and check __TOPIC__ outputs in pjh456's __TOPIC__ style. Use when the user asks to apply pjh __TOPIC__ style, mentions __TOPIC__ rules, or asks for a __TOPIC__-style result."
---

# __SKILL_NAME__

Personal style for __TOPIC__. Read only the reference for the rule set
being applied.

## Workflow

1. **Check the CLI.** Run `command -v __CLI_BIN__`. If the CLI is
   missing, stop and tell the user to install it with
   `curl -fsSL https://raw.githubusercontent.com/pjh456/__SKILL_NAME__/main/install.sh | sh`.
   If the CLI is present, run `__CLI_BIN__ require --min 0.1.0`; if
   that fails, stop and tell the user to upgrade with the same command.
2. **Read before acting.** Read the target input and the matching file
   under `references/`; never draft from filenames or memory.
3. **Apply the rules.** Use the template under `templates/` when the
   style produces text, and keep every rule from the reference.
4. **Run the checks.** Run `__CLI_BIN__ check --strict` on the result
   and fix every finding. `--json` is available for machine output. A
   checked line containing `__TOPIC__.example.panic` makes check exit
   `2` with a rule panic error; delete the line or replace
   `ExampleRule`.
5. **Report.** Output only what the rules ask for and state which
   checks ran.

## Hard rules

- **CLI is authoritative.** `__CLI_BIN__ check --strict` must pass
  before a result is final; do not hand-wave a failing check.
- **Read the input first.** Read the defined input before writing one
  word.
- **One job per run.** If the input spans multiple concerns, report the
  split first instead of producing one mixed result.
- **No invented facts.** Ask when a guess is required; never invent
  names, versions, or history.
- **Read only references for this task.** Do not load every reference
  file at once.

<!-- Replace these placeholder rules with the real hard rules for __SKILL_NAME__. -->
