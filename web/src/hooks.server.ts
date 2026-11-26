// Every request the server answers passes here. The developers' pages (/dev/…, the kit's showcase)
// exist under `vite dev` only: a built server answers 404 for them, their data requests included.
import { dev } from '$app/env';
import type { Handle } from '@sveltejs/kit/hooks';

export const handle: Handle = ({ event, resolve }) => {
  if (!dev && (event.url.pathname === '/dev' || event.url.pathname.startsWith('/dev/'))) {
    return new Response('Not found', { status: 404 });
  }
  return resolve(event);
};
