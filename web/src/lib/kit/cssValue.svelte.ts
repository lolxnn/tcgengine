// A value CSS decides, followed by script: a custom property that a container query sets on an element
// (`--split-axis: y` on a narrow board, `--side: sheet` on a narrow game), read whenever the element's
// size changes (a container query's answer changes only with a size). Script never measures content to
// make such a decision; it reads the one CSS made (docs/architectures/web.md §6.4, "The table's regions").
//
//   let box = $state<HTMLElement>();
//   const axis = cssValue(() => box, '--split-axis', 'x');   // axis.value: 'x' or 'y'

export function cssValue(el: () => HTMLElement | undefined, prop: string, fallback: string): { readonly value: string } {
  let value = $state(fallback);
  $effect(() => {
    const e = el();
    if (!e) return;
    const read = () => {
      value = getComputedStyle(e).getPropertyValue(prop).trim() || fallback;
    };
    read();
    const ro = new ResizeObserver(read);
    ro.observe(e);
    // The decision may follow an ancestor's size (the container), not only its own.
    if (e.parentElement) ro.observe(e.parentElement);
    return () => ro.disconnect();
  });
  return {
    get value() {
      return value;
    },
  };
}
