// UART console: an ANSI/VT100 terminal on a canvas. Bytes the Elf II transmits go
// into the Vt100 screen; keys typed here go back to the UART receive path as the
// ANSI sequences a terminal sends (arrow keys, Home/End, function keys, Ctrl+key).
import { Vt100, ATTR, fgOf, bgOf } from './vt100.js';

const CELL_W = 9;
const CELL_H = 18;
const PAD = 6;
const FONT = '15px ui-monospace, "Cascadia Mono", Consolas, monospace';
const DEFAULT_FG = '#d4d4d4';
const DEFAULT_BG = '#000000';
// Colours 0-7, then the bright 8-15.
const PALETTE = [
  '#000000', '#cd3131', '#0dbc79', '#e5e510', '#2472c8', '#bc3fbc', '#11a8cd', '#e5e5e5',
  '#666666', '#f14c4c', '#23d18b', '#f5f543', '#3b8eea', '#d670d6', '#29b8db', '#ffffff',
];

const FKEYS = {
  F1: 'OP', F2: 'OQ', F3: 'OR', F4: 'OS',
  F5: '[15~', F6: '[17~', F7: '[18~', F8: '[19~', F9: '[20~', F10: '[21~', F11: '[23~', F12: '[24~',
};
const NAV = { PageUp: '[5~', PageDown: '[6~', Insert: '[2~', Delete: '[3~' };

/**
 * A keydown event -> the text to send to the UART, or null to leave the key alone
 * (so the browser can still paste, reload and so on).
 *   appCursor  the guest set application cursor keys (DECCKM): arrows send ESC O x
 *   bsCtrlH    Backspace sends ^H (08) instead of DEL (7F)
 */
export function keyToText(e, appCursor = false, bsCtrlH = false) {
  const k = e.key;
  if (e.metaKey) return null;
  if (e.ctrlKey && !e.altKey && k.length === 1) {
    if (k === ' ' || k === '@') return '\x00';
    const c = k.toUpperCase().charCodeAt(0);
    if (c >= 0x41 && c <= 0x5A) {
      return String.fromCharCode(c & 0x1F);
    }
    if (c >= 0x5B && c <= 0x5F) return String.fromCharCode(c & 0x1F); // [ \ ] ^ _
    if (k === '?') return '\x7f';
    return null;
  }
  const arrows = { ArrowUp: 'A', ArrowDown: 'B', ArrowRight: 'C', ArrowLeft: 'D', Home: 'H', End: 'F' };
  if (arrows[k]) return `\x1b${appCursor ? 'O' : '['}${arrows[k]}`;
  if (NAV[k]) return `\x1b${NAV[k]}`;
  if (FKEYS[k]) return `\x1b${FKEYS[k]}`;
  if (k === 'Tab') return e.shiftKey ? '\x1b[Z' : '\t';
  const simple = { Enter: '\r', Escape: '\x1b', Backspace: bsCtrlH ? '\b' : '\x7f' }[k];
  if (simple !== undefined) return e.altKey ? `\x1b${simple}` : simple;
  if (k.length >= 1 && [...k].length === 1) return e.altKey ? `\x1b${k}` : k;
  return null;
}

export class UartConsole {
  constructor(canvas, send) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.send = send;
    this.blink = true;
    this.bsCtrlH = document.getElementById('console-bs');
    this.screen = new Vt100(80, 24, (reply) => this.input(reply));
    this.drawn = -1;
    this.resize(80, 24);
    canvas.addEventListener('keydown', (e) => this.onKey(e));
    canvas.addEventListener('paste', (e) => {
      e.preventDefault();
      this.paste(e.clipboardData.getData('text'));
    });
    canvas.addEventListener('mousedown', () => canvas.focus());
    setInterval(() => { this.blink = !this.blink; this.draw(true); }, 530);
  }

  /** New screen size in characters. Clears the screen (the guest cannot be told). */
  resize(cols, rows) {
    this.screen.resize(cols, rows);
    const dpr = window.devicePixelRatio || 1;
    const w = cols * CELL_W + 2 * PAD;
    const h = rows * CELL_H + 2 * PAD;
    this.canvas.width = w * dpr;
    this.canvas.height = h * dpr;
    this.canvas.style.aspectRatio = `${w} / ${h}`;
    this.canvas.style.maxWidth = `${Math.round(w * 1.25)}px`;
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.drawn = -1;
    this.draw(true);
  }

  get cols() { return this.screen.cols; }

  get rows() { return this.screen.rows; }

  /** Bytes transmitted by the Elf II. */
  write(bytes) {
    if (!bytes || !bytes.length) return;
    this.screen.write(bytes);
    this.draw(false);
  }

  clear() {
    this.screen.write('\x1b[2J\x1b[H');
    this.draw(false);
  }

  text() {
    return this.screen.lines().join('\n').replace(/\n+$/, '');
  }

  input(text) {
    if (text) this.send({ type: 'console-input', text });
  }

  paste(text) {
    this.input(text ? text.replace(/\r?\n/g, '\r') : '');
  }

  onKey(e) {
    const text = keyToText(e, this.screen.appCursorKeys, this.bsCtrlH?.checked);
    if (text === null) return;
    // Ctrl+V pastes (the paste event delivers the text); everything else is sent.
    if (e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'v') return;
    e.preventDefault();
    this.input(text);
  }

  draw(force) {
    const s = this.screen;
    const focused = document.activeElement === this.canvas;
    const stamp = s.version * 2 + (this.blink || !focused ? 1 : 0);
    if (!force && stamp === this.drawn) return;
    this.drawn = stamp;
    const ctx = this.ctx;
    const w = s.cols * CELL_W + 2 * PAD;
    const h = s.rows * CELL_H + 2 * PAD;
    ctx.fillStyle = DEFAULT_BG;
    ctx.fillRect(0, 0, w, h);
    ctx.textBaseline = 'top';
    const cursorAt = s.cursorVisible && (this.blink || !focused) ? s.row * s.cols + s.col : -1;
    for (let r = 0; r < s.rows; r++) {
      for (let c = 0; c < s.cols; c++) {
        const i = r * s.cols + c;
        const a = s.attrs[i];
        const code = s.ch[i];
        let fg = fgOf(a) ? PALETTE[fgOf(a) - 1 + ((a & ATTR.BOLD) && fgOf(a) <= 8 ? 8 : 0)] : DEFAULT_FG;
        let bg = bgOf(a) ? PALETTE[bgOf(a) - 1] : null;
        if (a & ATTR.REVERSE) { const t = fg; fg = bg ?? DEFAULT_BG; bg = t; }
        if (i === cursorAt) { const t = fg; fg = bg ?? DEFAULT_BG; bg = t; }
        const x = PAD + c * CELL_W;
        const y = PAD + r * CELL_H;
        if (bg) { ctx.fillStyle = bg; ctx.fillRect(x, y, CELL_W, CELL_H); }
        if (code !== 32) {
          ctx.font = (a & ATTR.BOLD) ? `bold ${FONT}` : FONT;
          ctx.fillStyle = fg;
          ctx.fillText(String.fromCharCode(code), x, y + 1);
        }
        if (a & ATTR.UNDERLINE) { ctx.fillStyle = fg; ctx.fillRect(x, y + CELL_H - 2, CELL_W, 1); }
      }
    }
  }
}
