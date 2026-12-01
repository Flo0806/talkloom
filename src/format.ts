/** `0:07`, `12:34`, `1:02:03` */
export function formatDuration(ms: number): string {
  const total = Math.floor(ms / 1000);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = String(total % 60).padStart(2, "0");
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${seconds}`
    : `${minutes}:${seconds}`;
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** `874 MB`, `1,2 GB` */
export function formatBytes(bytes: number): string {
  const gb = bytes / 1e9;
  if (gb >= 1) return `${gb.toLocaleString("de-DE", { maximumFractionDigits: 1 })} GB`;
  return `${Math.round(bytes / 1e6)} MB`;
}

const languageNames = new Intl.DisplayNames(["de"], { type: "language" });

/** `de` -> `Deutsch` */
export function languageName(code: string): string {
  try {
    return languageNames.of(code) ?? code;
  } catch {
    return code;
  }
}

/** `noch etwa 4 Min.` */
export function formatRemaining(seconds: number): string {
  if (seconds < 50) return "gleich fertig";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `noch etwa ${minutes} Min.`;
  const hours = Math.floor(minutes / 60);
  return `noch etwa ${hours} Std. ${minutes % 60} Min.`;
}
