; The outline: each card (or test) by its name, each prelude definition by its name.

(list
  .
  (symbol) @context
  (#any-of? @context "card" "test" "back-face" "half")
  .
  (string) @name) @item

(list
  .
  (symbol) @context
  (#any-of? @context "defverb" "defselector" "defkeyword")
  .
  (symbol) @name) @item
