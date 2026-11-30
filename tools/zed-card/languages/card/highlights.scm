; The card language's highlighting (node names: tools/tree-sitter-card/grammar.js).

(comment) @comment
(string) @string
(number) @number

; Mana symbols: {2}{W}, {T}.
(mana) @constant

; Options: :up-to, :zone.
(keyword) @property

; Definitions and the forms that make a card's structure.
(list
  .
  (symbol) @keyword
  (#any-of? @keyword
    "card" "back-face" "half" "adventure" "prepare-spell" "token" "emblem"
    "spell" "triggered" "activated" "static" "loyalty-ability" "delayed" "chapter" "class-level"
    "defverb" "defselector" "defkeyword" "test"))

; Any other form's head: what it does.
(list
  .
  (symbol) @function
  (#not-any-of? @function
    "card" "back-face" "half" "adventure" "prepare-spell" "token" "emblem"
    "spell" "triggered" "activated" "static" "loyalty-ability" "delayed" "chapter" "class-level"
    "defverb" "defselector" "defkeyword" "test"))

["(" ")"] @punctuation.bracket
