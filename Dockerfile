# The simulator, for play (docs/architectures/multiplayer.md): the engine as wasm, the page, and a
# small Node server with the relay. No gate, no tests.
#
#   docker build -t tcg .
#   docker run -d --name tcg --restart unless-stopped -p 127.0.0.1:8080:8080 tcg
#
# A proxy in front does TLS (the page needs https) and must pass WebSockets on (/relay).

FROM rust:1.100.0-slim AS engine
# The image's compiler (rust-toolchain.toml names the same one, with parts not needed here).
ENV RUSTUP_TOOLCHAIN=1.100.0 CARGO_INCREMENTAL=0
RUN rustup target add wasm32-unknown-unknown
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release --locked -p tcg-play --target wasm32-unknown-unknown \
 && cargo build --release --locked -p tcg-cli
COPY cards cards
COPY docs/cr/cr.txt docs/cr/cr.txt
RUN ./target/release/tcg bundle \
 && cp target/wasm32-unknown-unknown/release/tcg_play.wasm docs/cr/cr.txt web/public/

FROM node:24-slim AS page
WORKDIR /web
COPY web/package.json ./
RUN npm install --no-audit --no-fund
COPY web ./
COPY --from=engine /src/web/public ./public/
ENV VITE_RELAY=/relay
RUN npm run build && node compress.mjs

FROM node:24-slim
WORKDIR /web
ENV NODE_ENV=production
COPY web/package.json ./
RUN npm install --omit=dev --no-audit --no-fund && npm cache clean --force
COPY web/server.mjs ./
COPY --from=page /web/dist ./dist
USER node
EXPOSE 8080
HEALTHCHECK CMD node -e "fetch('http://127.0.0.1:'+(process.env.PORT||8080)+'/healthz').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"
CMD ["node", "server.mjs"]
