export interface RecordingOptions {
  format: "webm" | "mp4";
  quality: "compact" | "standard" | "high";
  audio: boolean;
}
export const defaults: RecordingOptions = {
  format: "webm",
  quality: "standard",
  audio: false,
};
export const bitrates = {
  compact: 2_000_000,
  standard: 6_000_000,
  high: 12_000_000,
};
export function encoding({ format, audio, quality }: RecordingOptions) {
  const types =
    format === "mp4"
      ? [
          audio
            ? "video/mp4;codecs=avc1.42001f,mp4a.40.2"
            : "video/mp4;codecs=avc1.42001f",
          "video/mp4",
        ]
      : [
          audio ? "video/webm;codecs=vp8,opus" : "video/webm;codecs=vp8",
          "video/webm",
        ];
  const mimeType = types.find((type) => MediaRecorder.isTypeSupported(type));
  if (!mimeType)
    throw new Error(
      format === "mp4"
        ? "MP4 unavailable. Select WebM in Preferences."
        : "This WebView2 runtime cannot encode WebM.",
    );
  return { mimeType, videoBitsPerSecond: bitrates[quality] };
}
