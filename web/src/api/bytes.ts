/** Audio as the messages of a live session carry it. */

/** The bytes of `piece`, little-endian, in base64. */
export function toBase64(piece: Int16Array): string {
  const bytes = new Uint8Array(piece.length * 2);
  const view = new DataView(bytes.buffer);
  piece.forEach((sample, index) => view.setInt16(index * 2, sample, true));
  return btoa(String.fromCharCode(...bytes));
}

/** The bytes that `text` holds in base64. */
export function fromBase64(text: string): Uint8Array {
  return Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
}

/** `path` of this gateway, as the address of a WebSocket. */
export function socketAddress(path: string): URL {
  const address = new URL(path, window.location.href);
  address.protocol = address.protocol === 'https:' ? 'wss:' : 'ws:';
  return address;
}
