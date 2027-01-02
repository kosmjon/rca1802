---
inclusion: always
---
# GIT Commit
I will handle all commit and push you are free to suggest when is a good time to commit and what the commit msg could be.

# Terminal Execution Rules
- Do NOT redirect stderr to stdout (`2>&1`) in PowerShell commands, as warnings trigger false exit code 1 failures.
- Append `; exit 0` or inspect output text rather than relying solely on exit codes for commands that emit warnings to stderr.

# MOL1802
Write code in tight, expressive, idiomatic MOL1802 unless otherwise specified. The MT1802 source is offers good examples.

# Style
Semi-colon should immediate at end of statements and then space until comments start in column 37.

Bad
LABEL:      (R7++):D+(RX):(R2)      ; Comment
Good
LABEL:      (R7++):D+(RX):(R2);     Comment
