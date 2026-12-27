const TARGET_MIC_RATE = 16000;

function bytesToBase64(bytes: Uint8Array): string {
  const chunkSize = 0x8000;
  let binary = '';
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode(...slice);
  }
  return btoa(binary);
}

function base64ToInt16(base64: string): Int16Array {
  const binary = atob(base64);
  const len = binary.length;
  const bytes = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return new Int16Array(bytes.buffer, bytes.byteOffset, Math.floor(bytes.byteLength / 2));
}

function downsampleToInt16(input: Float32Array, inputRate: number, targetRate: number): Int16Array {
  if (inputRate === targetRate) {
    const out = new Int16Array(input.length);
    for (let i = 0; i < input.length; i++) {
      const s = Math.max(-1, Math.min(1, input[i]));
      out[i] = s < 0 ? Math.round(s * 0x8000) : Math.round(s * 0x7fff);
    }
    return out;
  }
  const ratio = inputRate / targetRate;
  const outLen = Math.max(1, Math.round(input.length / ratio));
  const out = new Int16Array(outLen);
  for (let i = 0; i < outLen; i++) {
    const start = i * ratio;
    const end = Math.min(input.length, (i + 1) * ratio);
    let sum = 0;
    let count = 0;
    for (let j = Math.floor(start); j < Math.ceil(end); j++) {
      sum += input[j] ?? 0;
      count += 1;
    }
    const avg = count > 0 ? sum / count : 0;
    const s = Math.max(-1, Math.min(1, avg));
    out[i] = s < 0 ? Math.round(s * 0x8000) : Math.round(s * 0x7fff);
  }
  return out;
}

function computeRms(input: Float32Array): number {
  let sumSq = 0;
  for (let i = 0; i < input.length; i++) {
    sumSq += input[i] * input[i];
  }
  return Math.min(1, Math.sqrt(sumSq / Math.max(1, input.length)) * 3.5);
}

export class PcmPlayer {
  private ctx: AudioContext | null = null;
  private nextStartTime = 0;
  private activeSources = new Set<AudioBufferSourceNode>();

  private ensureContext(): AudioContext {
    if (!this.ctx || this.ctx.state === 'closed') {
      this.ctx = new AudioContext();
    }
    if (this.ctx.state === 'suspended') {
      this.ctx.resume().catch(() => {});
    }
    return this.ctx;
  }

  enqueue(base64Pcm: string, sampleRate = 24000): void {
    try {
      const ctx = this.ensureContext();
      const int16 = base64ToInt16(base64Pcm);
      if (int16.length === 0) return;

      const buffer = ctx.createBuffer(1, int16.length, sampleRate);
      const channel = buffer.getChannelData(0);
      for (let i = 0; i < int16.length; i++) {
        channel[i] = int16[i] / 32768;
      }

      const src = ctx.createBufferSource();
      src.buffer = buffer;
      src.connect(ctx.destination);

      const startAt = Math.max(ctx.currentTime + 0.02, this.nextStartTime);
      this.nextStartTime = startAt + buffer.duration;
      this.activeSources.add(src);
      src.onended = () => {
        this.activeSources.delete(src);
      };
      src.start(startAt);
    } catch {
      // Ignore malformed audio chunk gracefully without crashing the live session.
    }
  }

  interrupt(): void {
    for (const src of this.activeSources) {
      try {
        src.stop();
      } catch {
        // Already ended.
      }
    }
    this.activeSources.clear();
    if (this.ctx) {
      this.nextStartTime = this.ctx.currentTime;
    } else {
      this.nextStartTime = 0;
    }
  }

  dispose(): void {
    this.interrupt();
    if (this.ctx && this.ctx.state !== 'closed') {
      this.ctx.close().catch(() => {});
    }
    this.ctx = null;
  }
}

export interface MicCaptureController {
  stop: () => void;
}

export async function startMicCapture(
  echoSuppression: boolean,
  onChunk: (base64Pcm: string, sampleRate: number) => void,
  onLevel: (rms: number) => void,
  isMuted: () => boolean,
  device?: string | null,
  onEnded?: () => void
): Promise<MicCaptureController> {
  if (!navigator.mediaDevices?.getUserMedia) {
    throw new Error('Microphone API is unavailable in this environment.');
  }

  const stream = await navigator.mediaDevices.getUserMedia({
    audio: {
      ...(device ? {deviceId: {exact: device}} : {}),
      channelCount: 1,
      echoCancellation: echoSuppression,
      noiseSuppression: echoSuppression,
      autoGainControl: true
    }
  });

  if (onEnded) stream.getAudioTracks()[0]?.addEventListener('ended', onEnded, {once: true});
  try {
    const ctx = new AudioContext();
    if (ctx.state === 'suspended') {
      await ctx.resume();
    }
    const source = ctx.createMediaStreamSource(stream);
    const silentGain = ctx.createGain();
    silentGain.gain.value = 0;
    silentGain.connect(ctx.destination);

    let pending: Int16Array[] = [];
    let pendingLen = 0;
    const emitSamples = (floats: Float32Array) => {
      const muted = isMuted();
      onLevel(muted ? 0 : computeRms(floats));
      if (muted) {
        pending = [];
        pendingLen = 0;
        return;
      }
      const pcm16 = downsampleToInt16(floats, ctx.sampleRate, TARGET_MIC_RATE);
      pending.push(pcm16);
      pendingLen += pcm16.length;
      // Send ~100ms chunks (1600 samples at 16 kHz = 3200 bytes PCM).
      if (pendingLen >= 1600) {
        const merged = new Int16Array(pendingLen);
        let offset = 0;
        for (const p of pending) {
          merged.set(p, offset);
          offset += p.length;
        }
        pending = [];
        pendingLen = 0;
        const bytes = new Uint8Array(merged.buffer, merged.byteOffset, merged.byteLength);
        onChunk(bytesToBase64(bytes), TARGET_MIC_RATE);
      }
    };

    let node: AudioNode | null = null;
    let stopped = false;

    try {
      if (ctx.audioWorklet) {
        await ctx.audioWorklet.addModule('/pcm-processor.js');
        const worklet = new AudioWorkletNode(ctx, 'sage-pcm-processor');
        worklet.port.onmessage = (ev: MessageEvent<Float32Array>) => {
          if (!stopped && ev.data) emitSamples(ev.data);
        };
        source.connect(worklet);
        worklet.connect(silentGain);
        node = worklet;
      } else {
        throw new Error('AudioWorklet unavailable');
      }
    } catch {
      const scriptNode = ctx.createScriptProcessor(2048, 1, 1);
      scriptNode.onaudioprocess = (ev) => {
        if (stopped) return;
        const data = ev.inputBuffer.getChannelData(0);
        emitSamples(new Float32Array(data));
      };
      source.connect(scriptNode);
      scriptNode.connect(silentGain);
      node = scriptNode;
    }

    return {
      stop() {
        if (stopped) return;
        stopped = true;
        onLevel(0);
        try {
          node?.disconnect();
          source.disconnect();
          silentGain.disconnect();
        } catch {
          // Ignore teardown races.
        }
        for (const track of stream.getTracks()) {
          track.stop();
        }
        ctx.close().catch(() => {});
      }
    };
  } catch (err) {
    stream.getTracks().forEach(track => track.stop());
    throw err;
  }
}

export interface ScreenShareController {
  capture: (force?: boolean) => Promise<void>;
  stop: () => void;
  width: number;
  height: number;
  label: string;
}

export async function startScreenShare(
  onFrame: (jpegBase64: string, previewDataUrl: string, force: boolean) => Promise<void>,
  onEnded: () => void,
  fps = 0.5
): Promise<ScreenShareController> {
  if (!navigator.mediaDevices?.getDisplayMedia) {
    throw new Error('Screen sharing (getDisplayMedia) is unavailable in this environment.');
  }

  const stream = await navigator.mediaDevices.getDisplayMedia({
    video: {
      width: { ideal: 1280, max: 1920 },
      height: { ideal: 720, max: 1080 },
      frameRate: { ideal: fps, max: 2 }
    },
    audio: false
  });

  const videoTrack = stream.getVideoTracks()[0];
  if (!videoTrack) {
    stream.getTracks().forEach((t) => t.stop());
    throw new Error('No screen video track was selected.');
  }

  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.srcObject = stream;
  try { await video.play(); }
  catch (err) { stream.getTracks().forEach(track => track.stop()); throw err; }

  const canvas = document.createElement('canvas');
  const ctx = canvas.getContext('2d');
  if (!ctx) {
    stream.getTracks().forEach((t) => t.stop());
    throw new Error('Could not initialize canvas for screen frame encoding.');
  }

  let stopped = false;
  let sendingFrame = false;

  const captureAndSend = async (force = false) => {
    if (stopped || sendingFrame || video.videoWidth === 0 || video.videoHeight === 0) {
      if (force) throw Error('Screen frame unavailable. Try again.');
      return;
    }
    sendingFrame = true;
    try {
      const maxDim = 1280;
      const scale = Math.min(1, maxDim / Math.max(video.videoWidth, video.videoHeight));
      const w = Math.max(1, Math.round(video.videoWidth * scale));
      const h = Math.max(1, Math.round(video.videoHeight * scale));
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      ctx.drawImage(video, 0, 0, w, h);
      const dataUrl = canvas.toDataURL('image/jpeg', 0.72);
      const base64 = dataUrl.split(',')[1] ?? '';
      if (base64) {
        await onFrame(base64, dataUrl, force);
      }
    } finally {
      sendingFrame = false;
    }
  };

  // The owner explicitly requests the initial frame after the share is registered.
  const timer = window.setInterval(() => {
    captureAndSend().catch(ended);
  }, Math.round(1000 / Math.max(0.5, fps)));

  const stop = () => {
    if (stopped) return;
    stopped = true;
    window.clearInterval(timer);
    video.pause();
    video.srcObject = null;
    for (const t of stream.getTracks()) {
      t.stop();
    }
  };

  function ended() {
    if (stopped) return;
    stop();
    onEnded();
  }
  videoTrack.addEventListener('ended', ended, { once: true });

  const settings = videoTrack.getSettings();
  return {
    stop,
    capture: captureAndSend,
    width: settings.width ?? video.videoWidth ?? 1280,
    height: settings.height ?? video.videoHeight ?? 720,
    label: videoTrack.label || 'Shared screen'
  };
}
