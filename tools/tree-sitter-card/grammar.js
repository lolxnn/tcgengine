/**
 * The card language's surface syntax (`.card` cards and the prelude, `.sx` scenarios), for editors and
 * ast-grep (toolchain step 3, docs/archive/ROADMAP-to-2026-12-01.md). It reads exactly what `crates/tcg-lang/src/reader.rs`
 * reads: lists, strings with `\` escapes, `;` comments to the end of the line, and atoms (any run of
 * characters up to whitespace, a parenthesis, `"` or `;`). A gate test checks that the two agree on
 * every file. Atoms are told apart for highlighting and patterns: keywords (`:up-to`), mana
 * (`{2}{W}`), numbers, and symbols (everything else: `+1/+1`, `controlled-by`, `$X`).
 */
module.exports = grammar({
  name: 'card',

  extras: $ => [/\s/, $.comment],

  rules: {
    source: $ => repeat($._form),

    _form: $ => choice($.list, $.string, $.keyword, $.mana, $.number, $.symbol),

    list: $ => seq('(', repeat($._form), ')'),

    string: $ => token(seq('"', repeat(choice(/[^"\\]/, /\\[\s\S]/)), '"')),

    comment: $ => token(seq(';', /[^\n]*/)),

    // The same run of characters in each; the longest match wins, and among equal lengths the
    // higher precedence: `2` is a number, `+1/+1` a symbol.
    keyword: $ => token(prec(3, /:[^\s()";]+/)),
    mana: $ => token(prec(3, /\{[^\s()";]*/)),
    number: $ => token(prec(2, /[+-]?[0-9]+/)),
    symbol: $ => token(prec(1, /[^\s()";]+/)),
  },
});
