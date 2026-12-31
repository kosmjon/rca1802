// The speaker on Q: plays the samples the machine makes (config "speaker") through
// Web Audio. The worker sends a chunk of samples about every 16 ms; each chunk is
// scheduled right after the previous one, a little ahead of the audio clock, so the
// sound is continuous while the emulator keeps real-time pace.
//
// Browsers start audio only from a user gesture, so sound is off until the Sound
// button is clicked; the choice is remembered, and the next click on the page after
// a reload resumes it.

const LEAD_S = 0.06;      // schedule this far ahead of the audio clock
const MAX_AHEAD_S = 0.3;  // more queued than this (the emulator ran fast): drop a chunk

export class SpeakerPlayer {
  constructor(button) {
    this.button = button;
    this.ctx = null;
    this.next = 0;
    this.fitted = false;
    this.wanted = localStorage.getItem('elf2.sound') === 'on';
    button.addEventListener('click', () => this.setWanted(!this.wanted));
    // A remembered "on" needs a gesture before the browser lets it play.
    const resume = () => { if (this.wanted) this.start(); };
    document.addEventListener('pointerdown', resume, { once: true });
    document.addEventListener('keydown', resume, { once: true });
    this.show();
  }

  setWanted(on) {
    this.wanted = on;
    localStorage.setItem('elf2.sound', on ? 'on' : 'off');
    if (on) this.start();
    else if (this.ctx) this.ctx.suspend();
    this.show();
  }

  start() {
    if (!this.ctx) {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) return;
      this.ctx = new Ctx();
    }
    this.ctx.resume();
    this.next = 0;
  }

  // Whether the machine has a speaker (rate > 0); the button shows only then.
  setFitted(rate) {
    const fitted = rate > 0;
    if (fitted === this.fitted) return;
    this.fitted = fitted;
    this.show();
  }

  show() {
    this.button.hidden = !this.fitted;
    this.button.textContent = this.wanted ? '🔊 Sound on' : '🔈 Sound off';
    this.button.setAttribute('aria-pressed', String(this.wanted));
  }

  // A chunk of samples (Float32Array, -1..1) at `rate` Hz.
  play(rate, samples) {
    this.setFitted(rate);
    const ctx = this.ctx;
    if (!this.wanted || !ctx || ctx.state !== 'running' || !samples.length) return;
    const now = ctx.currentTime;
    if (this.next < now + 0.01) this.next = now + LEAD_S;   // first chunk, or an underrun
    if (this.next > now + MAX_AHEAD_S) return;              // too far ahead: skip this chunk
    const buf = ctx.createBuffer(1, samples.length, rate);
    buf.copyToChannel(samples, 0);
    const src = ctx.createBufferSource();
    src.buffer = buf;
    src.connect(ctx.destination);
    src.start(this.next);
    this.next += samples.length / rate;
  }
}
