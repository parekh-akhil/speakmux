/**
 * WAV files: writing 16-bit mono PCM, and reading a clip's length from its
 * bytes. The length is measured from the data, not from the header's size
 * fields, because some providers stream WAV with a placeholder length
 * (0xFFFFFFFF) there.
 */

/** Writes `samples` (from -1 to 1) as a 16-bit mono WAV file. */
export function encodeWav(samples: Float32Array, sampleRate: number): ArrayBuffer {
  const dataBytes = samples.length * 2;
  const buffer = new ArrayBuffer(44 + dataBytes);
  const view = new DataView(buffer);
  writeAscii(view, 0, 'RIFF');
  view.setUint32(4, 36 + dataBytes, true);
  writeAscii(view, 8, 'WAVE');
  writeAscii(view, 12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // one channel
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true); // bytes per second
  view.setUint16(32, 2, true); // bytes per frame
  view.setUint16(34, 16, true); // bits per sample
  writeAscii(view, 36, 'data');
  view.setUint32(40, dataBytes, true);
  let offset = 44;
  for (const sample of samples) {
    const clamped = Math.max(-1, Math.min(1, sample));
    view.setInt16(offset, clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff, true);
    offset += 2;
  }
  return buffer;
}

function writeAscii(view: DataView, offset: number, text: string): void {
  for (let index = 0; index < text.length; index += 1) {
    view.setUint8(offset + index, text.charCodeAt(index));
  }
}

function readAscii(view: DataView, offset: number, length: number): string {
  let text = '';
  for (let index = 0; index < length; index += 1) {
    text += String.fromCharCode(view.getUint8(offset + index));
  }
  return text;
}

/** How the samples of a WAV file are written, and where they start. */
export interface WavFormat {
  channels: number;
  sampleRate: number;
  bits: number;
  /** The bytes of one sample of every channel. */
  frameBytes: number;
  /** Where the first sample is, in bytes from the start of the file. */
  dataStart: number;
}

/**
 * Reads the header of a WAV file from its start. `'more'` when `bytes` end
 * before the samples start; null when they are not a PCM WAV file.
 */
export function wavFormat(bytes: Uint8Array): WavFormat | 'more' | null {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (bytes.byteLength < 12) return 'more';
  if (readAscii(view, 0, 4) !== 'RIFF' || readAscii(view, 8, 4) !== 'WAVE') return null;
  let offset = 12;
  let format: Omit<WavFormat, 'dataStart'> | null = null;
  while (offset + 8 <= bytes.byteLength) {
    const id = readAscii(view, offset, 4);
    const size = view.getUint32(offset + 4, true);
    const body = offset + 8;
    if (id === 'fmt ' && body + 16 <= bytes.byteLength) {
      format = {
        channels: view.getUint16(body + 2, true),
        sampleRate: view.getUint32(body + 4, true),
        frameBytes: view.getUint16(body + 12, true),
        bits: view.getUint16(body + 14, true),
      };
    } else if (id === 'data') {
      if (format === null || format.frameBytes === 0 || format.sampleRate === 0) return null;
      return { ...format, dataStart: body };
    }
    if (size === 0xffffffff) return null;
    offset = body + size + (size % 2);
  }
  return 'more';
}

/**
 * The length in seconds of a WAV clip: every whole frame from the start of
 * its first data chunk to the end of the file. Null when the bytes are not
 * a PCM WAV whose length can be measured.
 */
export function wavDuration(bytes: ArrayBuffer): number | null {
  const format = wavFormat(new Uint8Array(bytes));
  if (format === null || format === 'more') return null;
  const frames = Math.floor((bytes.byteLength - format.dataStart) / format.frameBytes);
  return frames / format.sampleRate;
}

/**
 * The WAV file whose `parts` have all arrived, with its real length in the
 * header in place of the placeholder, so that every program can read it.
 */
export function wholeWav(parts: Uint8Array[]): Blob {
  const file = new Uint8Array(parts.reduce((sum, part) => sum + part.byteLength, 0));
  let offset = 0;
  for (const part of parts) {
    file.set(part, offset);
    offset += part.byteLength;
  }
  const format = wavFormat(file);
  if (format !== null && format !== 'more') {
    const view = new DataView(file.buffer);
    view.setUint32(4, file.byteLength - 8, true);
    view.setUint32(format.dataStart - 4, file.byteLength - format.dataStart, true);
  }
  return new Blob([file], { type: 'audio/wav' });
}
