class SagePcmProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this._chunks = [];
    this._length = 0;
    // Flush roughly every ~2048 input frames (~43ms at 48kHz, ~128ms at 16kHz)
    this._targetFrames = 2048;
  }

  process(inputs) {
    const input = inputs[0];
    if (!input || !input[0] || input[0].length === 0) {
      return true;
    }
    const channel = input[0];
    const copy = new Float32Array(channel.length);
    copy.set(channel);
    this._chunks.push(copy);
    this._length += copy.length;

    if (this._length >= this._targetFrames) {
      const merged = new Float32Array(this._length);
      let offset = 0;
      for (const c of this._chunks) {
        merged.set(c, offset);
        offset += c.length;
      }
      this._chunks = [];
      this._length = 0;
      this.port.postMessage(merged, [merged.buffer]);
    }
    return true;
  }
}

registerProcessor('sage-pcm-processor', SagePcmProcessor);
