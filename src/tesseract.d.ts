declare module "tesseract.js-core/tesseract-core-simd-lstm.js" {
  interface Engine {
    FS: { writeFile(path: string, bytes: Uint8Array): void };
    TessBaseAPI: new () => {
      Init(directory: string, languages: string, mode: number): number;
      SetImageFile(): number;
      Recognize(monitor: null): number;
      GetUTF8Text(): string;
      End(): void;
    };
  }
  export default function initialize(options: {
    wasmBinary: ArrayBuffer;
    printErr: () => void;
    TesseractProgress: () => void;
  }): Promise<Engine>;
}
