#!/bin/sh
# Regenerate the card language's tree-sitter parser after editing tools/tree-sitter-card/grammar.js,
# and compile it for ast-grep (sgconfig.yml). Needs the tree-sitter CLI (npm install -g tree-sitter-cli).
# The generated src/ is committed: only a grammar change needs this. The gate's test
# (tcg-lang tests/grammar.rs) compiles the library itself and checks the grammar against the reader.
set -e
cd "$(dirname "$0")/../tools/tree-sitter-card"
tree-sitter generate --abi 14
mkdir -p ../../target/tree-sitter-card
cc -shared -fPIC -O2 -I src src/parser.c -o ../../target/tree-sitter-card/card.so
echo "-> tools/tree-sitter-card/src (generated), target/tree-sitter-card/card.so"
