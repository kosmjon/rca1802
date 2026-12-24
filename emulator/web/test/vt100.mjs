// Node test of the ANSI/VT100 screen engine (no browser needed):
//   node web/test/vt100.mjs
import assert from 'node:assert/strict';
import { Vt100, ATTR, fgOf, bgOf } from '../js/vt100.js';
import { keyToText } from '../js/console.js';

let count = 0;
function test(name, fn) {
  try {
    fn();
    count++;
  } catch (e) {
    console.error(`FAIL ${name}`);
    throw e;
  }
}
const ESC = '\x1b';
const screen = (cols = 20, rows = 6) => {
  const replies = [];
  const s = new Vt100(cols, rows, (r) => replies.push(r));
  s.replies = replies;
  return s;
};
const at = (s) => [s.row, s.col];

test('text, CR LF and autowrap', () => {
  const s = screen(5, 3);
  s.write('abcdefgh\r\nxy');
  assert.deepEqual(s.lines(), ['abcde', 'fgh', 'xy']);
  assert.deepEqual(at(s), [2, 2]);
});

test('the last column waits to wrap until the next character', () => {
  const s = screen(5, 2);
  s.write('abcde');
  assert.deepEqual(at(s), [0, 4]);
  s.write('f');
  assert.deepEqual(s.lines(), ['abcde', 'f']);
});

test('autowrap off overwrites the last column', () => {
  const s = screen(5, 2);
  s.write(`${ESC}[?7labcdefg`);
  assert.deepEqual(s.lines(), ['abcdg', '']);
});

test('scrolling at the bottom', () => {
  const s = screen(4, 3);
  s.write('1\r\n2\r\n3\r\n4');
  assert.deepEqual(s.lines(), ['2', '3', '4']);
});

test('cursor positioning and movement', () => {
  const s = screen();
  s.write(`${ESC}[3;5H`);
  assert.deepEqual(at(s), [2, 4]);
  s.write(`${ESC}[2A${ESC}[3C`);
  assert.deepEqual(at(s), [0, 7]);
  s.write(`${ESC}[B${ESC}[2D`);
  assert.deepEqual(at(s), [1, 5]);
  s.write(`${ESC}[H`);
  assert.deepEqual(at(s), [0, 0]);
  s.write(`${ESC}[4;4f${ESC}[G`);
  assert.deepEqual(at(s), [3, 0]);
  s.write(`${ESC}[10G${ESC}[2d`);
  assert.deepEqual(at(s), [1, 9]);
  s.write(`${ESC}[2E`);
  assert.deepEqual(at(s), [3, 0]);
  s.write(`${ESC}[1F`);
  assert.deepEqual(at(s), [2, 0]);
});

test('positions clamp to the screen', () => {
  const s = screen(10, 4);
  s.write(`${ESC}[99;99H`);
  assert.deepEqual(at(s), [3, 9]);
  s.write(`${ESC}[99A${ESC}[99D`);
  assert.deepEqual(at(s), [0, 0]);
});

test('erase in line', () => {
  const s = screen(6, 2);
  s.write(`abcdef${ESC}[1;3H${ESC}[K`);
  assert.equal(s.lines()[0], 'ab');
  s.write(`${ESC}[1;1Habcdef${ESC}[1;3H${ESC}[1K`);
  assert.equal(s.lines()[0], '   def');
  s.write(`${ESC}[2K`);
  assert.equal(s.lines()[0], '');
});

test('erase in display', () => {
  const s = screen(4, 3);
  s.write('aaaa\r\nbbbb\r\ncccc');
  s.write(`${ESC}[2;3H${ESC}[J`);
  assert.deepEqual(s.lines(), ['aaaa', 'bb', '']);
  s.write(`${ESC}[1J`);
  assert.deepEqual(s.lines(), ['', '', '']);
  s.write(`xx${ESC}[2J`);
  assert.deepEqual(s.lines(), ['', '', '']);
});

test('insert and delete line', () => {
  const s = screen(3, 4);
  s.write('a\r\nb\r\nc\r\nd');
  s.write(`${ESC}[2;1H${ESC}[L`);
  assert.deepEqual(s.lines(), ['a', '', 'b', 'c']);
  s.write(`${ESC}[M`);
  assert.deepEqual(s.lines(), ['a', 'b', 'c', '']);
  s.write(`${ESC}[2M`);
  assert.deepEqual(s.lines(), ['a', '', '', '']);
});

test('insert, delete and erase characters', () => {
  const s = screen(8, 1);
  s.write(`abcdef${ESC}[1;3H${ESC}[2@`);
  assert.equal(s.lines()[0], 'ab  cdef');
  s.write(`${ESC}[3P`);
  assert.equal(s.lines()[0], 'abdef');
  s.write(`${ESC}[1;1H${ESC}[2X`);
  assert.equal(s.lines()[0], '  def');
});

test('scroll region: LF at the bottom margin scrolls only the region', () => {
  const s = screen(3, 5);
  s.write('1\r\n2\r\n3\r\n4\r\n5');
  s.write(`${ESC}[2;4r`); // also homes the cursor
  assert.deepEqual(at(s), [0, 0]);
  s.write(`${ESC}[4;1H\n`);
  assert.deepEqual(s.lines(), ['1', '3', '4', '', '5']);
  assert.deepEqual(at(s), [3, 0]);
});

test('reverse index at the top margin scrolls the region down', () => {
  const s = screen(3, 5);
  s.write('1\r\n2\r\n3\r\n4\r\n5');
  s.write(`${ESC}[2;4r${ESC}[2;1H${ESC}M`);
  assert.deepEqual(s.lines(), ['1', '', '2', '3', '5']);
});

test('insert line is confined to the scroll region', () => {
  const s = screen(3, 5);
  s.write('1\r\n2\r\n3\r\n4\r\n5');
  s.write(`${ESC}[2;4r${ESC}[3;1H${ESC}[L`);
  assert.deepEqual(s.lines(), ['1', '2', '', '3', '5']);
});

test('SU and SD scroll the region', () => {
  const s = screen(3, 3);
  s.write('1\r\n2\r\n3');
  s.write(`${ESC}[S`);
  assert.deepEqual(s.lines(), ['2', '3', '']);
  s.write(`${ESC}[T`);
  assert.deepEqual(s.lines(), ['', '2', '3']);
});

test('origin mode positions inside the region', () => {
  const s = screen(5, 6);
  s.write(`${ESC}[3;5r${ESC}[?6h${ESC}[1;1H`);
  assert.deepEqual(at(s), [2, 0]);
  s.write(`${ESC}[9;1H`);
  assert.deepEqual(at(s), [4, 0]);
  s.write(`${ESC}[6n`);
  assert.deepEqual(s.replies, [`${ESC}[3;1R`]);
});

test('save and restore cursor (ESC 7/8 and CSI s/u)', () => {
  const s = screen();
  s.write(`${ESC}[3;4H${ESC}7${ESC}[1;1H${ESC}8`);
  assert.deepEqual(at(s), [2, 3]);
  s.write(`${ESC}[5;6H${ESC}[s${ESC}[H${ESC}[u`);
  assert.deepEqual(at(s), [4, 5]);
});

test('save and restore keep the text attributes', () => {
  const s = screen();
  s.write(`${ESC}[1;31m${ESC}7${ESC}[0m${ESC}8`);
  assert.equal(s.attr & ATTR.BOLD, ATTR.BOLD);
  assert.equal(fgOf(s.attr), 2);
});

test('SGR attributes are stored per cell', () => {
  const s = screen();
  s.write(`a${ESC}[1mb${ESC}[4mc${ESC}[7md${ESC}[0me`);
  const a = (i) => s.attrs[i];
  assert.equal(a(0), 0);
  assert.equal(a(1), ATTR.BOLD);
  assert.equal(a(2), ATTR.BOLD | ATTR.UNDERLINE);
  assert.equal(a(3), ATTR.BOLD | ATTR.UNDERLINE | ATTR.REVERSE);
  assert.equal(a(4), 0);
});

test('SGR colours', () => {
  const s = screen();
  s.write(`${ESC}[32;45mx${ESC}[91;104my${ESC}[39;49mz`);
  assert.equal(fgOf(s.attrs[0]), 3);
  assert.equal(bgOf(s.attrs[0]), 6);
  assert.equal(fgOf(s.attrs[1]), 10);
  assert.equal(bgOf(s.attrs[1]), 13);
  assert.equal(s.attrs[2], 0);
});

test('256-colour and RGB sequences are consumed without side effects', () => {
  const s = screen();
  s.write(`${ESC}[38;5;200mA${ESC}[48;2;1;2;3mB`);
  assert.equal(s.lines()[0], 'AB');
  assert.equal(s.attrs[1], 0);
});

test('erased cells take the current background', () => {
  const s = screen(4, 1);
  s.write(`${ESC}[44m${ESC}[2K`);
  assert.equal(bgOf(s.attrs[0]), 5);
});

test('tabs every 8 columns, HTS and TBC', () => {
  const s = screen(40, 2);
  s.write('\t');
  assert.deepEqual(at(s), [0, 8]);
  s.write('\t');
  assert.deepEqual(at(s), [0, 16]);
  s.write(`${ESC}[1;5H${ESC}H\r\t`);
  assert.deepEqual(at(s), [0, 4]);
  s.write(`${ESC}[3g\r\t`);
  assert.deepEqual(at(s), [0, 39]);
});

test('backspace moves left without erasing and stops at column 0', () => {
  const s = screen();
  s.write('ab\b\bc\b\b\b');
  assert.equal(s.lines()[0], 'cb');
  assert.deepEqual(at(s), [0, 0]);
});

test('cursor visibility and application cursor keys', () => {
  const s = screen();
  assert.equal(s.cursorVisible, true);
  s.write(`${ESC}[?25l${ESC}[?1h`);
  assert.equal(s.cursorVisible, false);
  assert.equal(s.appCursorKeys, true);
  s.write(`${ESC}[?25h${ESC}[?1l`);
  assert.equal(s.cursorVisible, true);
  assert.equal(s.appCursorKeys, false);
});

test('device reports', () => {
  const s = screen();
  s.write(`${ESC}[4;7H${ESC}[6n${ESC}[5n${ESC}[c`);
  assert.deepEqual(s.replies, [`${ESC}[4;7R`, `${ESC}[0n`, `${ESC}[?1;2c`]);
});

test('unknown sequences, OSC strings and charset selects do not disturb the screen', () => {
  const s = screen();
  s.write(`a${ESC}]0;window title\x07b${ESC}(Bc${ESC}]2;x${ESC}\\d${ESC}[?1049h${ESC}=${ESC}>e`);
  assert.equal(s.lines()[0], 'abcde');
});

test('a sequence split across writes is still understood', () => {
  const s = screen();
  s.write(`${ESC}[`);
  s.write('3;');
  s.write('4H');
  assert.deepEqual(at(s), [2, 3]);
});

test('CAN aborts an escape sequence', () => {
  const s = screen();
  s.write(`${ESC}[3\x18x`);
  assert.equal(s.lines()[0], 'x');
});

test('RIS clears everything and resets modes', () => {
  const s = screen();
  s.write(`hello${ESC}[?7l${ESC}[2;4r${ESC}c`);
  assert.deepEqual(s.lines(), ['', '', '', '', '', '']);
  assert.equal(s.autowrap, true);
  assert.equal(s.bottom, 5);
});

test('bytes: Uint8Array input and 8-bit characters', () => {
  const s = screen();
  s.write(new Uint8Array([0x41, 0xE9]));
  assert.equal(s.lines()[0], 'A\u00e9');
});

test('a full-screen redraw like an editor does', () => {
  const s = screen(10, 4);
  s.write(`${ESC}[2J${ESC}[H~\r\n~\r\n~${ESC}[4;1H${ESC}[7m-- INS --${ESC}[0m${ESC}[1;1H`);
  assert.deepEqual(s.lines(), ['~', '~', '~', '-- INS --']);
  assert.equal(s.attrs[3 * 10] & ATTR.REVERSE, ATTR.REVERSE);
  assert.deepEqual(at(s), [0, 0]);
});

const key = (k, o = {}) => keyToText(
  { key: k, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, ...o },
  o.app,
  o.bs,
);

test('keys: printable, Enter, Tab, Escape, Backspace', () => {
  assert.equal(key('a'), 'a');
  assert.equal(key('A'), 'A');
  assert.equal(key('Enter'), '\r');
  assert.equal(key('Tab'), '\t');
  assert.equal(key('Tab', { shiftKey: true }), '\x1b[Z');
  assert.equal(key('Escape'), '\x1b');
  assert.equal(key('Backspace'), '\x7f');
  assert.equal(key('Backspace', { bs: true }), '\b');
});

test('keys: arrows follow application cursor mode', () => {
  assert.equal(key('ArrowUp'), '\x1b[A');
  assert.equal(key('ArrowLeft'), '\x1b[D');
  assert.equal(key('ArrowUp', { app: true }), '\x1bOA');
  assert.equal(key('Home'), '\x1b[H');
  assert.equal(key('End', { app: true }), '\x1bOF');
});

test('keys: navigation and function keys', () => {
  assert.equal(key('PageUp'), '\x1b[5~');
  assert.equal(key('PageDown'), '\x1b[6~');
  assert.equal(key('Delete'), '\x1b[3~');
  assert.equal(key('Insert'), '\x1b[2~');
  assert.equal(key('F1'), '\x1bOP');
  assert.equal(key('F5'), '\x1b[15~');
  assert.equal(key('F12'), '\x1b[24~');
});

test('keys: Ctrl and Alt', () => {
  assert.equal(key('c', { ctrlKey: true }), '\x03');
  assert.equal(key('C', { ctrlKey: true, shiftKey: true }), '\x03');
  assert.equal(key('d', { ctrlKey: true }), '\x04');
  assert.equal(key('[', { ctrlKey: true }), '\x1b');
  assert.equal(key(' ', { ctrlKey: true }), '\x00');
  assert.equal(key('x', { altKey: true }), '\x1bx');
  assert.equal(key('1', { ctrlKey: true }), null);
  assert.equal(key('v', { metaKey: true }), null);
  assert.equal(key('Shift'), null);
  assert.equal(key('CapsLock'), null);
});

console.log(`vt100: ${count} tests passed`);
