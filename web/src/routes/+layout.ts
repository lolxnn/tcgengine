// Every page renders in the browser only (the engine is wasm, and nothing about a game can be
// rendered on a server), from an HTML shell built once (docs/architectures/web.md §2).
export const ssr = false;
export const prerender = true;
