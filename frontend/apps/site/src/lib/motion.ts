/** True when the visitor allows motion and the layout script opted this page in. */
export function canMove(): boolean {
  return document.documentElement.classList.contains("motion-ok") && !matchMedia("(prefers-reduced-motion: reduce)").matches;
}
