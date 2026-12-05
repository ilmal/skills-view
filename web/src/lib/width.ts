// The live pixel width of an element, for charts drawn at real size.
import {createSignal, onCleanup, type Accessor} from 'solid-js';

export function useWidth(initial = 800): [Accessor<number>, (el: HTMLElement) => void] {
  const [w, setW] = createSignal(initial);
  let ro: ResizeObserver | undefined;
  const ref = (el: HTMLElement): void => {
    ro?.disconnect();
    ro = new ResizeObserver((entries) => {
      const width = entries[0]?.contentRect.width;
      if (width !== undefined && width > 0) setW(Math.floor(width));
    });
    ro.observe(el);
  };
  onCleanup(() => ro?.disconnect());
  return [w, ref];
}
