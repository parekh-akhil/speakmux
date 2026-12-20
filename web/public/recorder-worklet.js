// The audio worklet of the Listen page's recorder: it passes each block of
// the microphone's first channel to the page, which writes the WAV file.
// It is a file of its own because an audio worklet must be loaded from a URL.
class SpeakmuxRecorder extends AudioWorkletProcessor {
  process(inputs) {
    const channel = inputs[0] && inputs[0][0];
    if (channel) {
      this.port.postMessage(channel.slice(0));
    }
    return true;
  }
}

registerProcessor('speakmux-recorder', SpeakmuxRecorder);
