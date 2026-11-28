// An error while the page renders or navigates (SvelteKit shows its error page, status 500): logged
// whole, with its stack (source maps name our files, vite.config.ts), and its message passed to the
// error page (routes/+error.svelte), so a report or a screenshot says what broke. SvelteKit's own
// errors (a page not found) keep their message.
import type { HandleClientError } from '@sveltejs/kit/hooks';

export const handleError: HandleClientError = ({ kind, error }) => {
  console.error(`[page error: ${kind}]`, error);
  if (kind !== 'unknown') return;
  return { message: error instanceof Error ? `${error.name}: ${error.message}` : String(error) };
};
