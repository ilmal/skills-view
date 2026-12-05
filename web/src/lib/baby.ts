// Baby mode: hide prompts and sessions outside the showcase so the workspace
// can be shown to someone. A display filter, not access control. On by
// default; remembered in a cookie.
import {createSignal} from 'solid-js';

const COOKIE = 'skills_baby';

function readCookie(): boolean {
  try {
    return !document.cookie.split('; ').includes(`${COOKIE}=off`);
  } catch {
    return true;
  }
}

const [baby, setBabySignal] = createSignal(readCookie());

export {baby};

export function setBaby(on: boolean): void {
  setBabySignal(on);
  try {
    document.cookie = `${COOKIE}=${on ? 'on' : 'off'}; path=/; max-age=31536000; samesite=lax`;
  } catch {
    // Sandboxed: in memory only.
  }
}
