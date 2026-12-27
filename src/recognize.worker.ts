import initialize from "tesseract.js-core/tesseract-core-simd-lstm.js";
import wasm from "tesseract.js-core/tesseract-core-simd-lstm.wasm?url";
import english from "@tesseract.js-data/eng/4.0.0_best_int/eng.traineddata.gz?url";
import german from "@tesseract.js-data/deu/4.0.0_best_int/deu.traineddata.gz?url";

async function asset(url: string, compressed = false) {
  const response = await fetch(url);
  if (!response.ok || !response.body) throw new Error("Missing OCR resource");
  if (!compressed) return response.arrayBuffer();
  return new Response(
    response.body.pipeThrough(new DecompressionStream("gzip")),
  ).arrayBuffer();
}

async function recognize(png: ArrayBuffer) {
  const [wasmBinary, eng, deu] = await Promise.all([
    asset(wasm),
    asset(english, true),
    asset(german, true),
  ]);
  const silent = () => undefined;
  const engine = await initialize({
    wasmBinary,
    printErr: silent,
    TesseractProgress: silent,
  });
  engine.FS.writeFile("/eng.traineddata", new Uint8Array(eng));
  engine.FS.writeFile("/deu.traineddata", new Uint8Array(deu));
  engine.FS.writeFile("/input", new Uint8Array(png));
  const api = new engine.TessBaseAPI();
  try {
    if (
      api.Init("/", "deu+eng", 1) !== 0 ||
      api.SetImageFile() !== 0 ||
      api.Recognize(null) !== 0
    )
      throw new Error("Recognition failed");
    return api.GetUTF8Text().trim();
  } finally {
    api.End();
  }
}

// Each request owns a fresh worker. The caller terminates it on close.
self.onmessage = (event: MessageEvent<ArrayBuffer>) => {
  void recognize(event.data)
    .then((text) => self.postMessage(text))
    .catch(() => self.postMessage(null));
};
