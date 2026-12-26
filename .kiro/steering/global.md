---
inclusion: always
---
# Terminal Execution Rules
- Do NOT redirect stderr to stdout (`2>&1`) in PowerShell commands, as warnings trigger false exit code 1 failures.
- Append `; exit 0` or inspect output text rather than relying solely on exit codes for commands that emit warnings to stderr.
