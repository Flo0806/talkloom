const AUDIO = ["flac", "wav", "mp3", "ogg", "opus", "m4a", "aac", "mp4", "mkv", "webm"];

export function isAudio(path: string): boolean {
  const ext = /\.([^./\\]+)$/.exec(path)?.[1]?.toLowerCase() ?? "";
  return AUDIO.includes(ext);
}

/** The files of a recording worth transcribing: one per person, so the mix only when it is alone. */
export function transcribable(files: string[]): string[] {
  const tracks = files.filter((f) => !/[\\/]Mix(?: \d+)?\.flac$/.test(f));
  return tracks.length > 0 ? tracks : files;
}
