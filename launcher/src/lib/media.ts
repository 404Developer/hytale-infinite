/** Videos are fetched once and played from memory, so they loop cleanly however they're served. */
const inMemory = new Map<string, Promise<string>>();

export function memoryUrl(url: string): Promise<string> {
  let p = inMemory.get(url);
  if (!p) {
    p = fetch(url)
      .then((r) => (r.ok ? r.blob() : Promise.reject(new Error(`HTTP ${r.status}`))))
      .then((b) => URL.createObjectURL(b))
      .catch(() => url);
    inMemory.set(url, p);
  }
  return p;
}

export const prefersReducedMotion = () =>
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
