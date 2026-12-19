# Debugging test1802 cases from VS Code (future)

Status: planned, not started. Do it after the VS Code extension (step 5 of
`vscode-webview-debug.md`) works. Nothing here changes what that step builds.

## Goal

From a `.t1802` file, start the source-level debugger on one case. It stops at
the routine under test, with the case's `given` values already applied. The user
steps through the routine's source, sets breakpoints, and reads registers and
memory. When the routine returns, the case's `expect` checks run and the result
(pass, or the failure lines) appears in the Debug Console.

## How test1802 works today (checked in the code)

- `build()` (`build.rs`) assembles each module with `asm1802 --obj` (or `mol1802`
  for `.m18`), adds a generated stub `PROC name / SEP R5 / ENDP` for each mock, and
  links with Link/02 (`-i -be -S`) into `<test folder>/build/t1802_<stem>.hex` and
  `.sym`. It passes no `-l`, so no listings are produced.
- `run_case()` (`rig.rs`) runs on the bare `cdp1802::Cpu` with its own 64K `Ram`
  bus, not on the `elf2::Machine` that `dap-core` uses. It:
  - copies the linked image, fills the stack, and writes a four-byte driver at
    `DRIVER`: `SEP R4`, the routine's address, `IDL`;
  - sets R0-RF to `A5xx` patterns, R2 = stack, R3 = driver, R4/R5 = the SCRT
    call/return routines (installed as fixtures at the top of memory, FE00-FFFF),
    P = 3, X = 2;
  - applies the case's `given` clauses and table or `forall` inputs;
  - loops: stop at `IDL`; fail if the cycle limit passes; when `P == 3` and R3 is a
    mock's stub address, run the mock's actions in Rust first; then `Cpu::step`;
  - checks that the CPU returned to `DRIVER + 4`, evaluates `expect`, table
    outputs, and the SCRT contract (R2 balanced, stack above entry untouched,
    `keeps` registers).
- Rust hooks (`rust:name`) are closures registered on a `Runner` in a custom test
  binary (`examples/hooks.rs`). The stock `test1802` binary has none. A case that
  uses a hook can only run in a binary that registers it.
- Because the rig uses real SCRT code, the debug session's SCRT call stack and
  Step Over/Into/Out work unchanged.

## Design

1. **Make the debug session independent of `Machine`.** `dap-core` today calls
   `elf2::Machine` directly (registers, `peek`, `poke`, `step`, `run`, breakpoints).
   Introduce a small `Target` trait with just what the session needs, implement it
   for `Machine`, and implement it for a test case in progress.
2. **Run the case in the existing rig, not in `Machine`.** Moving the rig onto
   `Machine` would change cycle counts and memory behavior that the tests depend
   on. The `before_step` hook in the trait lets the rig run its mocks exactly where
   it does now.
3. **The debug adapter lives in the test runner binary.** Because hooks live in
   user-built runner binaries, `Runner::main` gets a `--dap` mode that speaks DAP on
   stdio, the same as `dap1802`. Any runner, with its hooks registered, becomes a
   debug adapter. `launch.json` names the runner (default: the `test1802` binary).
4. **Stop at the routine.** The session starts at the driver, runs the SCRT call,
   and stops at the routine's first instruction (as Step Into does for a call).
   `stopOnEntry: false` runs to the first breakpoint instead.

Rejected: translating a case into a prologue program for the normal debugger. It
cannot reproduce mocks that run Rust code, hooks, or the SCRT contract checks.

## Tasks

Each task lists what proves it done. Keep every existing test passing at each step.

- [ ] **T1. `Target` trait in `dap-core`.** Define it with: read and write of D, DF,
  P, X, T, IE, Q and R0-RF; CPU state (running, idle); cycle count; `step()` returning
  cycles; `peek`/`poke`; `before_step()`; `config` clock rate for pacing; and optional
  terminal and front-panel methods (default: unsupported). Implement it for
  `Machine` (a thin wrapper). Change `Session` to use it, with a generic
  run-until-breakpoint loop and an optional fast path for `Machine::run`.
  *Done when:* the `dap-core`, `dap1802` and `elf2-wasm` DAP tests pass unchanged, and
  the wasm size and default web build are unchanged.
- [ ] **T2. Stop on `before_step` errors.** If `before_step` returns an error (a mock
  failed), the session stops with that message in the Debug Console.
  *Done when:* a unit test with a failing fake target shows the stop and the message.
- [ ] **T3. Split `run_case` into setup, step and finish.** In `test1802`, add a
  `CaseRun` with `start(plan, hooks, case)`, `step()` (including the mock
  interception and the cycle limit) and `finish() -> Outcome` (the `expect`, table
  output and SCRT checks). Rewrite `run_case` as those three calls.
  *Done when:* the whole test1802 suite and the sample `.t1802` files give the same
  results, cycle counts included.
- [ ] **T4. Build with listings.** Add a `listings` option to `build()` that passes
  `-l` to `asm1802` (and finds the equivalent for `mol1802`; check how `.m18`
  modules produce a listing). Return the listing paths and the `.sym` path in
  `Built`. Include the mock stubs' listing.
  *Done when:* a build with the option produces a `.lst` for every module, and
  `dap-core`'s source map loads them (PROC listings relocate through the `.sym`).
- [ ] **T5. List cases.** Add `Runner::list_cases(script)` and a `--list-cases FILE`
  option that prints JSON: block name, line, a stable case id, a label (for a
  table row or `forall` input, its values). The extension uses this for
  pickers and CodeLens, so it never parses `.t1802` itself.
  *Done when:* the output for `sample-code/scm/*.t1802` matches the cases the
  runner reports with `-v`.
- [ ] **T6. `Target` for a running case.** Implement `Target` for `CaseRun`: registers
  and memory from its `State`, `step()` and `before_step()` from T3. Include the
  `DRIVER + 4` return as the end of the run, and call `finish()` there.
  *Done when:* a Rust test steps a case to its end through the trait and gets the
  same `Outcome` as `run_case`.
- [ ] **T7. Shared stdio server loop.** Move the framing, message loop and pacing
  out of `dap1802` into a small library crate (for example `dap-stdio`) that takes a
  target and a launch handler. `dap1802` and the runners both use it.
  *Done when:* `dap1802`'s tests pass unchanged on top of the library.
- [ ] **T8. `--dap` mode in `Runner::main`.** With `--dap`, speak DAP on stdio.
  `launch` takes `{ test, case, listings?, stopOnEntry, fast }`: build the script (T4),
  start the case (T3), load the listings and `.sym` (as `dap1802` does), and stop at
  the routine (see Design 4). On the end of the run, print `PASS (N cycles)` or the
  failure lines, then send `terminated`. Mock calls can print one line each when
  `"logMocks": true`.
  *Done when:* an end-to-end test (like `dap1802`'s shell tests) debugs a case from a
  small `.t1802` file: stops in the routine, steps over a mocked call, reaches the
  end, and reports the result. A second test does it for a failing case.
- [ ] **T9. Extension support.** Add `"test"`, `"case"` and `"runner"` launch
  attributes under a new `rca1802-test` debugger type (or a `mode` of `rca1802`;
  decide when starting), a launch snippet, and a CodeLens "Debug case" above each
  block or case in `*.t1802` files (cases from T5). Show `Run`/`Debug` for the whole
  block as well.
  *Done when:* from a `.t1802` file in VS Code, the CodeLens starts a session that
  stops in the routine, with source shown from the listing.
- [ ] **T10. Documentation.** A section in `test1802/README.md` and in the
  extension README: how to debug a case, how to debug a case that uses hooks (use
  your runner binary), the stop at routine entry, and the limits below.

## Limits to document

- The stack view relies on the SCRT convention, as in normal debugging.
- Cases generated by `forall` can number in the hundreds; debug one at a time by
  its id.
- The `.t1802` file itself is not a debugged source; the debugger shows the
  routine's assembler source.
- Table cases run the same routine with different inputs; each is its own session.
- `.m18` modules debug as their generated `.asm`, as elsewhere.
- Hooks run at full speed inside a step; a hook that panics ends the session with
  its message.

## Open questions

- A separate debugger type or a `mode` under `rca1802`? (T9)
- Should a session offer "next case" without restarting? Nice to have, not in scope.
- Is `mol1802 --assemble-out` able to write a listing? (T4; check first, it may need
  a small change in `mol1802`.)
