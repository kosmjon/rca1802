// While VS Code is debugging this machine (see worker.js, "VS Code debugging"),
// VS Code owns run control and breakpoints. These worker messages are ignored
// then: the web debugger's own controls, and everything that would replace or
// rewrite the machine under the debug session.

export const DAP_BLOCKED = new Set([
  // RUN, LOAD and MP (hidden while attached; the R, L and M keys would still send them)
  'switch', 'reset-in',
  // web debugger
  'continue', 'stop', 'step', 'debug-reset', 'debug-open', 'dis-at', 'mem-at',
  'bp', 'set-reg', 'poke', 'serial-clear',
  // anything that loads into, or replaces, the machine
  'load', 'rom-add', 'rom-enable', 'rom-remove', 'power-cycle', 'boot-f000',
  // disk images are inserted into the machine the session is debugging
  'disk-load', 'disk-library-load', 'disk-blank', 'disk-eject', 'disk-read-only',
]);

// The blocked messages a user can trigger from a control that is still visible
// (a dropped file, say). These get an explanation; the rest are ignored silently.
export const DAP_EXPLAIN = new Set([
  'load', 'rom-add', 'rom-enable', 'rom-remove', 'power-cycle', 'boot-f000', 'reset-in',
]);

export const DAP_BLOCKED_MESSAGE = 'VS Code is debugging this machine. End the debug session to use this.';
