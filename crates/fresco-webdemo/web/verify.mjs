// WEB-1 runtime verification: instantiate the raw wasm module, render,
// hash the frame bytes in JS, and compare against the key the wasm
// side computed AND against the native x86_64 key.
import { readFileSync } from 'node:fs';

const EXPECTED_NATIVE = 4521563516370899387n;
const bytes = readFileSync('./fresco_webdemo.wasm');
const { instance } = await WebAssembly.instantiate(bytes, {});
const e = instance.exports;
const key = BigInt(e.fresco_webdemo_render());
const w = e.fresco_webdemo_width();
const h = e.fresco_webdemo_height();
const len = e.fresco_webdemo_frame_len();
const ptr = e.fresco_webdemo_frame_ptr();
const mem = new Uint8Array(e.memory.buffer, ptr, len);

let hash = 0xcbf29ce484222325n;
const PRIME = 0x100000001b3n;
for (const b of mem) {
  hash ^= BigInt(b);
  hash = (hash * PRIME) & 0xffffffffffffffffn;
}
console.log('wasm key:    ', key.toString());
console.log('js frame hash:', hash.toString());
console.log('native key:  ', EXPECTED_NATIVE.toString());
const ok = hash === key && key === EXPECTED_NATIVE;
console.log(ok ? 'PASS: wasm render == JS hash == native render (byte-exact across x86_64 and wasm32)' : 'FAIL');
process.exit(ok ? 0 : 1);
