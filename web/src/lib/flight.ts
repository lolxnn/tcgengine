// Where a card the player just dropped is on the screen: the next animation (animate.ts) starts it
// from there instead of from its place in the hand.
let dropped: { key: string; r: DOMRect } | null = null;

export function setDropped(key: string, r: DOMRect): void {
  dropped = { key, r };
}

export function clearDropped(): void {
  dropped = null;
}

export function droppedRect(key: string): DOMRect | null {
  return dropped?.key === key ? dropped.r : null;
}
