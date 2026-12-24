/* Runs the Voxform engine on the browser's audio thread. The code is the desktop engine, compiled to
   WebAssembly. Samples come in, go through it and go out. Nothing here stores or sends them. */

class VoxformProcessor extends AudioWorkletProcessor {
  constructor({ processorOptions: { bytes, voice, age, space, bypass } }) {
    super();
    const instance = new WebAssembly.Instance(new WebAssembly.Module(bytes), {});
    this.e = instance.exports;
    this.demo = this.e.vf_new(sampleRate);
    this.input = this.e.vf_input(this.demo);
    this.output = this.e.vf_output(this.demo);
    this.text = this.e.vf_text(this.demo);
    this.on = true;
    this.peak = [0, 0];
    this.count = 0;
    this.port.onmessage = ({ data }) => this.set(data);
    this.set({ voice, age, space, bypass });
  }

  put(id) {
    const at = new Uint8Array(this.e.memory.buffer, this.text, id.length);
    for (let i = 0; i < id.length; i++) at[i] = id.charCodeAt(i);
    return id.length;
  }

  set({ voice, age, space, bypass, end }) {
    if (voice !== undefined) this.e.vf_voice(this.demo, this.put(voice), age ?? 30);
    if (space !== undefined) this.e.vf_space(this.demo, this.put(space));
    if (bypass !== undefined) this.e.vf_bypass(this.demo, bypass ? 1 : 0);
    if (end) this.on = false;
  }

  process([input], [output]) {
    const n = output[0].length;
    // The buffer can move when the engine's memory grows, so the views are made for every block.
    const x = new Float32Array(this.e.memory.buffer, this.input, n);
    if (input.length) {
      x.set(input[0]);
      if (input.length > 1) for (let i = 0; i < n; i++) x[i] = (x[i] + input[1][i]) / 2;
    } else x.fill(0);
    let a = 0;
    for (let i = 0; i < n; i++) a = Math.max(a, Math.abs(x[i]));
    this.e.vf_process(this.demo, n);
    const y = new Float32Array(this.e.memory.buffer, this.output, n);
    let b = 0;
    for (let i = 0; i < n; i++) b = Math.max(b, Math.abs(y[i]));
    for (const channel of output) channel.set(y);
    this.peak[0] = Math.max(this.peak[0], a);
    this.peak[1] = Math.max(this.peak[1], b);
    if (++this.count === 4) {
      // Only two loudness values leave the audio thread, to draw the waveform on the page.
      this.port.postMessage(this.peak);
      this.peak = [0, 0];
      this.count = 0;
    }
    return this.on;
  }
}

registerProcessor('voxform', VoxformProcessor);
