# The simulator, for play (docs/architectures/web.md, multiplayer.md): the engine as wasm, the page
# (SvelteKit, adapter-node) and its Node server with the relay. No gate, no tests.
#
#   docker compose up -d --build      (compose.yaml)
#
# A proxy in front does TLS (the page needs https) and must pass WebSockets on (/relay).

FROM rust:1.100.0-slim AS engine
# The image's compiler (rust-toolchain.toml names the same one, with parts not needed here).
ENV RUSTUP_TOOLCHAIN=1.100.0 CARGO_INCREMENTAL=0
RUN rustup target add wasm32-unknown-unknown
ARG CARGO_BUILD_JOBS
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# The engine for the page is built for size and speed here only (dev builds stay incremental): fat LTO and one codegen
# unit, then wasm-opt below. Measured 2026-12-18 on the golden game (same hash as native): 5.80 MB -> 2.90 MB
# (gzip 1.54 -> 1.08 MB), 10.7 -> 10.2 ms a game.
RUN CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_INCREMENTAL=false \
    cargo build --release --locked -p tcg-play --target wasm32-unknown-unknown \
 && cargo build --release --locked -p tcg-cli
COPY cards cards
COPY docs/cr/cr.txt docs/cr/cr.txt
# tcg bundle writes web/src/lib/assets/pool.bundle; the page imports these files by URL (hashed names).
RUN ./target/release/tcg bundle \
 && cp target/wasm32-unknown-unknown/release/tcg_play.wasm docs/cr/cr.txt web/src/lib/assets/

FROM node:24-slim AS page
WORKDIR /web
COPY web/package.json ./
RUN npm install --no-audit --no-fund
COPY web ./
COPY --from=engine /src/web/src/lib/assets ./src/lib/assets/
# binaryen's optimizer (pinned), with exactly the features rustc enables for wasm32 by default, so it adds none.
RUN npx --yes -p binaryen@132.0.0 wasm-opt -O3 --enable-bulk-memory --enable-multivalue --enable-mutable-globals \
      --enable-nontrapping-float-to-int --enable-reference-types --enable-sign-ext \
      src/lib/assets/tcg_play.wasm -o src/lib/assets/tcg_play.wasm
ENV VITE_RELAY=/relay
# adapter-node compresses the assets itself.
RUN npm run messages && npm run build

FROM node:24-slim
WORKDIR /web
ENV NODE_ENV=production
COPY web/package.json ./
RUN npm install --omit=dev --no-audit --no-fund && npm cache clean --force
COPY web/server.mjs web/relay.mjs ./
COPY --from=page /web/build ./build
USER node
EXPOSE 8080
HEALTHCHECK CMD node -e "fetch('http://127.0.0.1:'+(process.env.PORT||8080)+'/healthz').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"
CMD ["node", "server.mjs"]
