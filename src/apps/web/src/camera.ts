/**
 * Reading a barcode or a QR code with the phone's camera (spec 131): the
 * browser's own `BarcodeDetector` where it has one and it answers, and where
 * it has none (Safari on an iPhone, Firefox) — or it names one that never
 * answers — the reader compiled into the client, `barcode-detector`'s
 * ponyfill over ZXing's WebAssembly, fetched from this server only then. A
 * code read fills the box a person would type it into and submits nothing;
 * no picture leaves the device or is kept.
 */

import zxingReader from "zxing-wasm/reader/zxing_reader.wasm?url";

/** What reads codes off a frame of the camera. */
export type Detector = {
  detect(source: CanvasImageSource): Promise<Array<{ rawValue: string }>>;
};

type DetectorClass = {
  new (options?: { formats?: string[] }): Detector;
  getSupportedFormats(): Promise<string[]>;
};

/** How long one frame may sit with a reader before that reader is not one. */
const FRAME_MS = 1000;

let made: Promise<Detector> | null = null;
let compiled: Promise<Detector> | null = null;

/** Whether this browser can show a camera at all. */
export function hasCamera(): boolean {
  return typeof navigator !== "undefined" && typeof navigator.mediaDevices?.getUserMedia === "function";
}

/** The reader compiled into the client, made once. */
function compiledReader(): Promise<Detector> {
  compiled ??= (async () => {
    const { BarcodeDetector, prepareZXingModule } = await import("barcode-detector/ponyfill");
    // The WebAssembly from this server, never a CDN: a workspace's screens
    // reach nothing but their own server.
    prepareZXingModule({
      overrides: {
        locateFile: (path: string, prefix: string) => (path.endsWith(".wasm") ? zxingReader : prefix + path),
      },
    });
    return new BarcodeDetector() as unknown as Detector;
  })();
  return compiled;
}

/** The reader, made once: the browser's, or the one compiled in. */
export function detector(): Promise<Detector> {
  made ??= (async () => {
    const native = (globalThis as { BarcodeDetector?: DetectorClass }).BarcodeDetector;
    if (native) {
      try {
        const formats = await native.getSupportedFormats();
        if (formats.length > 0) return new native({ formats });
      } catch {
        // A browser that names the class and cannot read is a browser
        // without one.
      }
    }
    return compiledReader();
  })();
  return made;
}

/** The camera facing away from the person, where a phone has two. */
export async function openCamera(): Promise<MediaStream> {
  return navigator.mediaDevices.getUserMedia({
    video: { facingMode: { ideal: "environment" } },
    audio: false,
  });
}

/** Stop every track, so the camera's light goes out. */
export function closeCamera(stream: MediaStream | null): void {
  for (const track of stream?.getTracks() ?? []) track.stop();
}

/**
 * One frame from `reader`. `"silent"` when it does not answer: Chromium can
 * name `BarcodeDetector`, list formats, and then never resolve `detect`.
 */
function readFrame(reader: Detector, video: HTMLVideoElement): Promise<Array<{ rawValue: string }> | "silent"> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return Promise.race([
    reader.detect(video).finally(() => {
      if (timer !== undefined) clearTimeout(timer);
    }),
    new Promise<"silent">((resolve) => {
      timer = setTimeout(() => resolve("silent"), FRAME_MS);
    }),
  ]);
}

/**
 * Read frames of a playing video until a code is found or `stopped` says to
 * stop: the first code's text, or null.
 */
export async function readFrom(video: HTMLVideoElement, stopped: () => boolean): Promise<string | null> {
  let reader = await detector();
  let fellBack = false;
  while (!stopped()) {
    if (video.readyState >= 2 && video.videoWidth > 0) {
      try {
        const found = fellBack ? await reader.detect(video) : await readFrame(reader, video);
        if (found === "silent") {
          fellBack = true;
          reader = await compiledReader();
          made = Promise.resolve(reader);
        } else {
          const code = found.find((one) => one.rawValue.trim() !== "")?.rawValue.trim();
          if (code) return code;
        }
      } catch {
        // A frame the reader could not take is the next frame's turn.
      }
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  return null;
}
