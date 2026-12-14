-- English morphology and token helpers for the normalized Oracle text format (harness/oracle_text.py).
resource ResEng = {
param
  Bool = False | True ;
  Number = Sg | Pl ;
  Agr = You | Third Number ;        -- subject agreement; You also covers the imperative
  Form = Pres Agr | Past Agr | Perf Agr ;   -- of an action: "draws", "drew", "(have) drawn"
  Mode = Lasting | OneShot ;        -- "has flying" (static) / "gains flying" (with a duration)
  Subj = Elided | Inner | Explicit ; -- "draw a card"; the same after a trigger; "you draw a card"
  DurWord = UntilEnd | ThisTurn | Inside | BeforeEach ;   -- Inside: the predicate says it itself; BeforeEach: "until end of turn for each ..."; "until end of turn" / "this turn": the predicate chooses
  Final = Dot | Quote ;             -- a sentence ending in a quoted ability has no period of its own
oper
  orB : Bool -> Bool -> Bool = \a, b -> case a of {True => True ; _ => b} ;
  SS : Type = {s : Str} ;
  N : Type = {s : Number => Str ; non : Str} ;
  V : Type = {bare, third, part, past, perf : Str} ;
  ss : Str -> SS = \s -> {s = s} ;
  ss2 : Str -> Str -> {s, non : Str} = \s, n -> {s = s ; non = n} ;
  mkN : Str -> Str -> Str -> N = \sg, pl, non -> {s = table {Sg => sg ; Pl => pl} ; non = non} ;
  third : Str -> Str = \v -> case v of {
    _ + ("s" | "x" | "ch" | "sh" | "z") => v + "es" ;
    x + "cry" => x + "cries" ;
    _ => v + "s"
  } ;
  past : Str -> Str = \v -> case v of {
    "cast" | "put" => v ; "draw" => "drew" ; "lose" => "lost" ; "win" => "won" ; "pay" => "paid" ; "take" => "took" ;
    "become" => "became" ; "choose" => "chose" ; "get" => "got" ; "have" => "had" ;
    "tap" | "untap" | "flip" | "skip" => v + "ped" ; "commit" => "committed" ; "copy" => "copied" ;
    _ + "e" => v + "d" ; _ => v + "ed"
  } ;
  perf : Str -> Str = \v -> case v of {
    "draw" => "drawn" ; "take" => "taken" ; "become" => "become" ; "choose" => "chosen" ; "get" => "gotten" ; _ => past v
  } ;
  mkV = overload {
    mkV : Str -> V = \v -> {bare = v ; third = third v ; part = [] ; past = past v ; perf = perf v} ;
    mkV : Str -> Str -> V = \v, p -> {bare = v ; third = third v ; part = p ; past = past v ; perf = perf v}
  } ;
  verb : V -> Agr -> Str = \v, a -> case a of {Third Sg => v.third ; _ => v.bare} ;
  agrOf : Form -> Agr = \f -> case f of {Pres a => a ; Past a => a ; Perf a => a} ;
  verbF : V -> Form -> Str = \v, f -> case f of {Pres a => verb v a ; Past _ => v.past ; Perf _ => v.perf} ;
  bare : Agr -> Form = \a -> Pres (case a of {You => You ; _ => Third Pl}) ;   -- "may search their library"
  a_Art : Str = pre {"a" | "e" | "i" | "o" | "A" | "E" | "I" | "O" | "un" | "hour" | "x" => "an" ; _ => "a"} ;
  isV : Agr -> Str = \a -> case a of {Third Sg => "is" ; _ => "are"} ;
  hasV : Agr -> Str = \a -> case a of {Third Sg => "has" ; _ => "have"} ;
}
