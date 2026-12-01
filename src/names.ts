const AUDIO = ["flac", "wav", "mp3", "ogg", "opus", "m4a", "aac", "mp4", "mkv", "webm"];

export function isAudio(path: string): boolean {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return AUDIO.includes(ext);
}

/**
 * The speaker a file stands for: Craig names tracks `3-telospyr.flac`, Talkloom
 * `Firefox - Tab.flac`; anything else is its file name without the extension.
 */
export function speakerName(path: string): string {
  const file = path.split(/[\\/]/).pop() ?? path;
  const stem = file.includes(".") ? file.slice(0, file.lastIndexOf(".")) : file;
  const craig = /^\d+-(.+)$/.exec(stem);
  return (craig?.[1] ?? stem).trim() || "Sprecher";
}

/** The files of a recording worth transcribing: one per person, so the mix only when it is alone. */
export function transcribable(files: string[]): string[] {
  const tracks = files.filter((f) => !/[\\/]Mix(?: \d+)?\.flac$/.test(f));
  return tracks.length > 0 ? tracks : files;
}
