// Heavy voltage: a charge that builds up while the button is held, silence, and a breaker that slams shut.
const Sound = {
  on: true, takes: {}, charging: null,
  async load() {
    this.ctx = new AudioContext({ latencyHint: 'interactive' });
    // Only the loudest peaks are rounded off, so that sounds may overlap.
    const lid = this.ctx.createWaveShaper(), curve = new Float32Array(4097);
    for (let i = 0; i < 4097; i++) { const x = (i / 2048 - 1) * 2, a = Math.abs(x); curve[i] = Math.sign(x) * (a < .7 ? a : .7 + .3 * Math.tanh((a - .7) / .3)); }
    lid.curve = curve;
    this.out = this.ctx.createGain(); this.out.gain.value = .5; // the curve covers twice the range
    this.out.connect(lid); lid.connect(this.ctx.destination);
    await Promise.all(['spinup', 'charge', 'slam', 'cut', 'release', 'relay', 'relay2', 'switch', 'here', 'restore'].map(async (name) => {
      this.takes[name] = await this.ctx.decodeAudioData(await (await fetch(`/sounds/${name}.mp3`)).arrayBuffer());
    }));
  },
  play(name, loud = 1, from = 0) {
    if (!this.on || !this.takes[name]) return null;
    this.ctx.resume();
    // The click is heard most. Two takes, each time a little higher or lower, so that it never sounds stamped.
    const click = name === 'relay'; if (click && (this.odd = !this.odd)) name = 'relay2';
    const source = this.ctx.createBufferSource(), gain = this.ctx.createGain();
    source.buffer = this.takes[name]; if (click) source.playbackRate.value = .96 + Math.random() * .08; gain.gain.value = loud;
    source.connect(gain); gain.connect(this.out); source.start(0, from);
    return { source, gain };
  },
  // Also with the sound off: another program has put the player on air, and they have to know.
  always(name) {
    if (this.on || !this.takes[name]) return this.play(name);
    this.ctx.resume(); const source = this.ctx.createBufferSource(); source.buffer = this.takes[name]; source.connect(this.ctx.destination); source.start(); this.forced = (this.forced ?? 0) + 1;
  },
  // Until somebody has seen it, and also with the sound off.
  alarm(on) {
    clearInterval(this.alarming); this.alarming = 0; if (!on || !this.ctx) return;
    const call = () => {
      this.ctx.resume();
      for (const [after, tone] of [[0, 392], [.34, 294]]) {
        const at = this.ctx.currentTime + after, horn = this.ctx.createOscillator(), soft = this.ctx.createBiquadFilter(), gain = this.ctx.createGain();
        horn.type = 'sawtooth'; horn.frequency.value = tone; soft.type = 'lowpass'; soft.frequency.value = 1500;
        gain.gain.setValueAtTime(0, at); gain.gain.linearRampToValueAtTime(.4, at + .02); gain.gain.setValueAtTime(.4, at + .26); gain.gain.linearRampToValueAtTime(0, at + .32);
        horn.connect(soft); soft.connect(gain); gain.connect(this.ctx.destination); horn.start(at); horn.stop(at + .34);
      }
      this.calls = (this.calls ?? 0) + 1;
    };
    call(); this.alarming = setInterval(call, 1300);
  },
  charge(done, name = 'charge') { this.hush(); this.charging = this.play(name, 1, done * HOLD); },
  hush(slow = .05) {
    if (!this.charging) return;
    const { source, gain } = this.charging, now = this.ctx.currentTime;
    this.charging = null;
    gain.gain.setTargetAtTime(0, now, slow);
    source.playbackRate.setTargetAtTime(.5, now, .12); // the voltage drops
    source.stop(now + slow * 8);
  },
  mute(off) { this.on = !off; if (off) { this.hush(.01); this.out?.gain.setValueAtTime(0, this.ctx.currentTime); } else this.out?.gain.setValueAtTime(.5, this.ctx.currentTime); }
};
