// A small ANSI/VT100 screen: a grid of character cells driven by a byte stream.
// No DOM here, so it runs under node for tests (web/test/vt100.mjs).
//
// Supported: printable text with autowrap, BS HT LF VT FF CR; cursor movement and
// positioning (CUU CUD CUF CUB CNL CPL CHA CUP HVP VPA); erase in line and display
// (EL ED ECH); insert/delete line (IL DL) and character (ICH DCH); scrolling
// (IND NEL RI, SU SD) with scroll regions (DECSTBM); save/restore cursor (ESC 7/8,
// CSI s/u); tab stops (HTS TBC); the SGR text attributes (bold, underline, reverse,
// 8 + 8 bright colours; 256-colour and RGB sequences are accepted and ignored);
// DECSET/DECRST for application cursor keys (?1), origin mode (?6), autowrap (?7)
// and cursor visibility (?25); device status and attributes reports (DSR, DA); RIS.
// Everything else (OSC strings, charset selection, other modes) is consumed and
// ignored so it cannot corrupt the display.
//
// Cell attribute word: bits 0-4 foreground (0 = default, 1-16 = colour 0-15), bits
// 5-9 background (same coding), bit 10 bold, bit 11 underline, bit 12 reverse.
export const ATTR = { BOLD: 1 << 10, UNDERLINE: 1 << 11, REVERSE: 1 << 12 };
const FG_MASK = 0x1F;
const BG_SHIFT = 5;
const BG_MASK = 0x1F << BG_SHIFT;
export const fgOf = (a) => a & FG_MASK;
export const bgOf = (a) => (a & BG_MASK) >> BG_SHIFT;

const GROUND = 0;
const ESC = 1;
const CSI = 2;
const OSC = 3;
const SKIP1 = 4; // ESC ( X, ESC # X ...: consume one more byte

export class Vt100 {
  constructor(cols = 80, rows = 24, onReply = () => {}) {
    this.onReply = onReply;
    this.cols = cols;
    this.rows = rows;
    this.reset();
  }

  /** Full reset (RIS). Keeps the size and the reply callback. */
  reset() {
    const n = this.cols * this.rows;
    this.ch = new Uint16Array(n).fill(32);
    this.attrs = new Int32Array(n);
    this.row = 0;
    this.col = 0;
    this.wrapPending = false;
    this.attr = 0;
    this.top = 0;
    this.bottom = this.rows - 1;
    this.saved = { row: 0, col: 0, attr: 0, wrapPending: false };
    this.autowrap = true;
    this.origin = false;
    this.cursorVisible = true;
    this.appCursorKeys = false;
    this.tabs = new Set();
    for (let c = 8; c < this.cols; c += 8) this.tabs.add(c);
    this.state = GROUND;
    this.params = [];
    this.priv = '';
    this.cur = null;
    this.oscEsc = false;
    this.version = (this.version || 0) + 1;
  }

  /** New size: contents are cleared (the guest has no way to learn the size). */
  resize(cols, rows) {
    this.cols = cols;
    this.rows = rows;
    this.reset();
  }

  /** Feed bytes (Uint8Array, array of numbers, or a string). */
  write(data) {
    if (typeof data === 'string') {
      for (let i = 0; i < data.length; i++) this.byte(data.charCodeAt(i) & 0xFF);
    } else {
      for (let i = 0; i < data.length; i++) this.byte(data[i]);
    }
    this.version++;
  }

  /** Screen text, one string per row with trailing blanks trimmed. */
  lines() {
    const out = [];
    for (let r = 0; r < this.rows; r++) {
      let s = '';
      for (let c = 0; c < this.cols; c++) s += String.fromCharCode(this.ch[r * this.cols + c]);
      out.push(s.replace(/ +$/, ''));
    }
    return out;
  }

  // ------------------------------------------------------------------ parser
  byte(b) {
    switch (this.state) {
      case ESC: return this.escByte(b);
      case CSI: return this.csiByte(b);
      case OSC:
        // Ends at BEL or ST (ESC \). CAN/SUB abort.
        if (b === 0x07 || b === 0x18 || b === 0x1A) this.state = GROUND;
        else if (this.oscEsc) { this.state = b === 0x5C ? GROUND : OSC; this.oscEsc = false; }
        else if (b === 0x1B) this.oscEsc = true;
        return undefined;
      case SKIP1: this.state = GROUND; return undefined;
      default: return this.groundByte(b);
    }
  }

  control(b) {
    switch (b) {
      case 0x08: if (this.col > 0) this.col--; this.wrapPending = false; return true; // BS
      case 0x09: this.tab(); return true;                                           // HT
      case 0x0A: case 0x0B: case 0x0C: this.index(); return true;                    // LF VT FF
      case 0x0D: this.col = 0; this.wrapPending = false; return true;               // CR
      default: return b < 0x20 || b === 0x7F; // BEL, SO, SI, NUL...: ignored
    }
  }

  groundByte(b) {
    if (b === 0x1B) { this.state = ESC; return; }
    if (b < 0x20 || b === 0x7F) { this.control(b); return; }
    this.put(b);
  }

  escByte(b) {
    if (b < 0x20) { // a control inside an escape is executed, the escape continues
      if (b === 0x18 || b === 0x1A) this.state = GROUND; else this.control(b);
      return;
    }
    this.state = GROUND;
    switch (String.fromCharCode(b)) {
      case '[': this.state = CSI; this.params = []; this.priv = ''; this.cur = null; break;
      case ']': this.state = OSC; this.oscEsc = false; break;
      case '(': case ')': case '*': case '+': case '#': case '%': this.state = SKIP1; break;
      case '7': this.saveCursor(); break;
      case '8': this.restoreCursor(); break;
      case 'D': this.index(); break;
      case 'E': this.col = 0; this.index(); break;
      case 'M': this.reverseIndex(); break;
      case 'H': this.tabs.add(this.col); break;
      case 'c': this.reset(); break;
      default: break; // ESC = , ESC > and the rest
    }
  }

  csiByte(b) {
    if (b === 0x1B) { this.state = ESC; return; }
    if (b === 0x18 || b === 0x1A) { this.state = GROUND; return; }
    if (b < 0x20) { this.control(b); return; }
    if (b >= 0x30 && b <= 0x39) { this.cur = (this.cur ?? 0) * 10 + (b - 0x30); return; }
    if (b === 0x3B || b === 0x3A) { this.params.push(this.cur); this.cur = null; return; }
    if (b >= 0x3C && b <= 0x3F) { this.priv += String.fromCharCode(b); return; }
    if (b >= 0x20 && b <= 0x2F) return; // intermediates: ignored
    this.params.push(this.cur);
    this.state = GROUND;
    this.csi(String.fromCharCode(b), this.params, this.priv);
  }

  // ------------------------------------------------------------------ actions
  put(b) {
    if (this.wrapPending) {
      if (this.autowrap) { this.col = 0; this.index(); }
      this.wrapPending = false;
    }
    const i = this.row * this.cols + this.col;
    this.ch[i] = b;
    this.attrs[i] = this.attr;
    if (this.col < this.cols - 1) this.col++;
    else this.wrapPending = true;
  }

  tab() {
    let c = this.col + 1;
    while (c < this.cols - 1 && !this.tabs.has(c)) c++;
    this.col = Math.min(c, this.cols - 1);
    this.wrapPending = false;
  }

  blank() {
    return this.attr & BG_MASK;
  }

  index() {
    if (this.row === this.bottom) this.scrollUp(this.top, this.bottom, 1);
    else if (this.row < this.rows - 1) this.row++;
    this.wrapPending = false;
  }

  reverseIndex() {
    if (this.row === this.top) this.scrollDown(this.top, this.bottom, 1);
    else if (this.row > 0) this.row--;
    this.wrapPending = false;
  }

  clearCells(from, to) { // [from, to) cell indexes
    this.ch.fill(32, from, to);
    this.attrs.fill(this.blank(), from, to);
  }

  scrollUp(top, bottom, n) {
    const w = this.cols;
    n = Math.min(n, bottom - top + 1);
    this.ch.copyWithin(top * w, (top + n) * w, (bottom + 1) * w);
    this.attrs.copyWithin(top * w, (top + n) * w, (bottom + 1) * w);
    this.clearCells((bottom + 1 - n) * w, (bottom + 1) * w);
  }

  scrollDown(top, bottom, n) {
    const w = this.cols;
    n = Math.min(n, bottom - top + 1);
    this.ch.copyWithin((top + n) * w, top * w, (bottom + 1 - n) * w);
    this.attrs.copyWithin((top + n) * w, top * w, (bottom + 1 - n) * w);
    this.clearCells(top * w, (top + n) * w);
  }

  saveCursor() {
    this.saved = { row: this.row, col: this.col, attr: this.attr, wrapPending: this.wrapPending };
  }

  restoreCursor() {
    this.row = Math.min(this.saved.row, this.rows - 1);
    this.col = Math.min(this.saved.col, this.cols - 1);
    this.attr = this.saved.attr;
    this.wrapPending = this.saved.wrapPending;
  }

  moveTo(row, col) { // 0-based, relative to the region in origin mode
    if (this.origin) {
      this.row = Math.min(Math.max(row + this.top, this.top), this.bottom);
    } else {
      this.row = Math.min(Math.max(row, 0), this.rows - 1);
    }
    this.col = Math.min(Math.max(col, 0), this.cols - 1);
    this.wrapPending = false;
  }

  csi(final, raw, priv) {
    const p = raw.map((v) => (v === null ? 0 : v));
    const n1 = Math.max(p[0] || 1, 1); // a count that defaults to 1
    const w = this.cols;
    switch (final) {
      case 'A': { // CUU: stops at the top margin when inside the region
        const lim = this.row >= this.top ? this.top : 0;
        this.row = Math.max(this.row - n1, lim);
        this.wrapPending = false;
        break;
      }
      case 'B': case 'e': { // CUD
        const lim = this.row <= this.bottom ? this.bottom : this.rows - 1;
        this.row = Math.min(this.row + n1, lim);
        this.wrapPending = false;
        break;
      }
      case 'C': case 'a': this.col = Math.min(this.col + n1, w - 1); this.wrapPending = false; break;
      case 'D': this.col = Math.max(this.col - n1, 0); this.wrapPending = false; break;
      case 'E': this.col = 0; this.csi('B', [n1], ''); break;
      case 'F': this.col = 0; this.csi('A', [n1], ''); break;
      case 'G': case '`': this.col = Math.min(n1 - 1, w - 1); this.wrapPending = false; break;
      case 'H': case 'f': this.moveTo(Math.max(p[0] || 1, 1) - 1, Math.max(p[1] || 1, 1) - 1); break;
      case 'd': this.moveTo(n1 - 1, this.col); break;
      case 'J': { // ED
        const here = this.row * w + this.col;
        const mode = p[0] || 0;
        if (mode === 0) this.clearCells(here, this.rows * w);
        else if (mode === 1) this.clearCells(0, here + 1);
        else if (mode === 2 || mode === 3) this.clearCells(0, this.rows * w);
        break;
      }
      case 'K': { // EL
        const start = this.row * w;
        const mode = p[0] || 0;
        if (mode === 0) this.clearCells(start + this.col, start + w);
        else if (mode === 1) this.clearCells(start, start + this.col + 1);
        else if (mode === 2) this.clearCells(start, start + w);
        break;
      }
      case 'X': this.clearCells(this.row * w + this.col, this.row * w + Math.min(this.col + n1, w)); break; // ECH
      case 'L': // IL
        if (this.row >= this.top && this.row <= this.bottom) {
          this.scrollDown(this.row, this.bottom, n1);
          this.col = 0;
          this.wrapPending = false;
        }
        break;
      case 'M': // DL
        if (this.row >= this.top && this.row <= this.bottom) {
          this.scrollUp(this.row, this.bottom, n1);
          this.col = 0;
          this.wrapPending = false;
        }
        break;
      case '@': { // ICH
        const n = Math.min(n1, w - this.col);
        const i = this.row * w + this.col;
        const end = (this.row + 1) * w;
        this.ch.copyWithin(i + n, i, end - n);
        this.attrs.copyWithin(i + n, i, end - n);
        this.clearCells(i, i + n);
        break;
      }
      case 'P': { // DCH
        const n = Math.min(n1, w - this.col);
        const i = this.row * w + this.col;
        const end = (this.row + 1) * w;
        this.ch.copyWithin(i, i + n, end);
        this.attrs.copyWithin(i, i + n, end);
        this.clearCells(end - n, end);
        break;
      }
      case 'S': this.scrollUp(this.top, this.bottom, n1); break;
      case 'T': this.scrollDown(this.top, this.bottom, n1); break;
      case 'r': { // DECSTBM
        const t = Math.max(p[0] || 1, 1) - 1;
        const b = Math.min(p[1] || this.rows, this.rows) - 1;
        if (t < b) {
          this.top = t;
          this.bottom = b;
          this.moveTo(0, 0);
        }
        break;
      }
      case 'g': if ((p[0] || 0) === 3) this.tabs.clear(); else if (!(p[0] || 0)) this.tabs.delete(this.col); break;
      case 'm': this.sgr(p.length ? p : [0]); break;
      case 's': if (!priv) this.saveCursor(); break;
      case 'u': if (!priv) this.restoreCursor(); break;
      case 'n':
        if (!priv && p[0] === 5) this.onReply('\x1b[0n');
        else if (!priv && p[0] === 6) {
          const r = this.origin ? this.row - this.top : this.row;
          this.onReply(`\x1b[${r + 1};${this.col + 1}R`);
        }
        break;
      case 'c': if (!priv && !(p[0] || 0)) this.onReply('\x1b[?1;2c'); break;
      case 'h': case 'l': if (priv === '?') for (const m of p) this.setMode(m, final === 'h'); break;
      default: break;
    }
  }

  setMode(mode, on) {
    switch (mode) {
      case 1: this.appCursorKeys = on; break;
      case 6: this.origin = on; this.moveTo(0, 0); break;
      case 7: this.autowrap = on; break;
      case 25: this.cursorVisible = on; break;
      default: break; // 47/1047/1049 (alternate screen), mouse, etc.
    }
  }

  sgr(p) {
    for (let i = 0; i < p.length; i++) {
      const v = p[i];
      if (v === 0) this.attr = 0;
      else if (v === 1) this.attr |= ATTR.BOLD;
      else if (v === 22) this.attr &= ~ATTR.BOLD;
      else if (v === 4) this.attr |= ATTR.UNDERLINE;
      else if (v === 24) this.attr &= ~ATTR.UNDERLINE;
      else if (v === 7) this.attr |= ATTR.REVERSE;
      else if (v === 27) this.attr &= ~ATTR.REVERSE;
      else if (v >= 30 && v <= 37) this.attr = (this.attr & ~FG_MASK) | (v - 30 + 1);
      else if (v === 39) this.attr &= ~FG_MASK;
      else if (v >= 40 && v <= 47) this.attr = (this.attr & ~BG_MASK) | ((v - 40 + 1) << BG_SHIFT);
      else if (v === 49) this.attr &= ~BG_MASK;
      else if (v >= 90 && v <= 97) this.attr = (this.attr & ~FG_MASK) | (v - 90 + 9);
      else if (v >= 100 && v <= 107) this.attr = (this.attr & ~BG_MASK) | ((v - 100 + 9) << BG_SHIFT);
      else if (v === 38 || v === 48) i += p[i + 1] === 5 ? 2 : p[i + 1] === 2 ? 4 : 0; // accepted, ignored
    }
  }
}
