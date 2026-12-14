-- | Wording that the typed IR does not hold. `norm` rewrites a core program so that phrases with one meaning have one form.
-- Every line here claims that two phrases mean the same, and the law plain (typed p) = norm p cannot test that claim:
-- a wrong line loses meaning unseen. So they are all in this file, to be read. A line that is not sure does not belong here.
--
-- `wordings` reads the same equations from right to left, for the way back to English: other phrases for a term. It keeps
-- only those whose normal form is that term, so a wrong line there can miss a phrase but never change a meaning.
module Wording (norm, wordings, parts) where

import Data.Char (toLower)
import Data.List (isPrefixOf, nub, partition, tails)
import qualified Core as C
import Core (Term (App, Num))

parts :: Term -> [Term]
parts t = case t of { App "and" xs -> xs; _ -> [t] }

norm :: C.Ability -> C.Ability
norm a0 = let a = unlet a0 in a {C.form = f (C.form a), C.gate = map go (C.gate a), C.limits = activateFirst (map go (C.limits a)), C.targets = map target (C.targets a), C.body = block (C.body a), C.modes = fmap (\(r, ms) -> (range r, [(map target t, block b) | (t, b) <- ms])) (C.modes a)}
  where
    f x = case x of { C.Triggered e -> C.Triggered (theHost (go e)); C.Activated c -> C.Activated (block c); C.Keyword k -> C.Keyword (go k); _ -> x }
    activateFirst ls = let (x, y) = partition (\l -> case l of { App "activate" _ -> True; _ -> False }) ls in x ++ y   -- the order of limits

-- | "~ gets +x/+0, where x is the number of …" is "~ gets +(the number of …)/+0": where x is defined is wording, so the
-- amount goes where x stood. Only for an ability with one definition of x, used once after it, and no other x (one from a
-- cost, a target or a limit keeps its definition): there the two say the same. Not where x is used twice: "where X is" is
-- counted once (107.3), and an amount said twice could be counted again after the first use changed it.
unlet :: C.Ability -> C.Ability
unlet a = case break isLet (C.body a) of
  (before, C.Let n : after)
    | not (any isLet after), not (any usesX before), not (usesTerm n), not (any (usesX . C.Fact []) (outside a)),
      length [() | s <- said, t <- C.stmtTerms s, u <- C.subterms t, u == x] == 1,
      occurrences (show x) (concatMap show said) == 1 ->   -- and none inside a granted ability, where subterms does not look
        a {C.body = before ++ map (C.mapTerms (C.replace x n)) after}
  _ -> a
  where
    x = App "x" []
    -- the statements after x is defined, as they are said: an exact count is held as both bounds ("discards x cards":
    -- at least x, at most x) but said once
    said = map (C.mapStmts exactOnce) (case break isLet (C.body a) of { (_, _ : r) -> r; _ -> [] })
    exactOnce s = case s of { C.Choose v p (C.Range lo (Just hi)) k | lo == hi -> C.Choose v p (C.Range lo Nothing) k; _ -> s }
    occurrences w t = length [() | u <- tails t, w `isPrefixOf` u]
    isLet s = case s of { C.Let _ -> True; _ -> False }
    usesTerm t = x `elem` C.subterms t
    usesX = not . null . C.walk (const []) (\t -> [[] | usesTerm t])
    outside b = [t | C.Activated c <- [C.form b], C.Fact _ t <- c] ++ [t | C.Triggered t <- [C.form b]] ++ C.gate b ++ C.limits b
      ++ concat [k : r1 : maybe [] pure r2 | C.Target _ (C.Range r1 r2) k <- C.allTargets b]
      ++ [t | C.Activated c <- [C.form b], s <- c, t <- C.stmtTerms s]

target :: C.Target -> C.Target
target (C.Target v r k) = C.Target v (range r) (go k)

range :: C.Range -> C.Range
range (C.Range x y) = C.Range (go x) (go <$> y)

block :: [C.Stmt] -> [C.Stmt]
block = concatMap (stmt . inside)
  where
    inside s = case s of
      C.Act v p x -> C.Act v (go p) (go x)
      C.Fact v x -> C.Fact v (go x)
      C.Choose v p r k -> C.Choose v (go p) (range r) (go k)
      C.May v p b -> C.May v (go p) (block b)
      C.If v c x y -> C.If v (go c) (block x) (block y)
      C.EachPlayer v k b -> C.EachPlayer v (go k) (block b)
      C.Times n b -> C.Times (go n) (block b)
      C.Lasting v w o cs -> C.Lasting v (go w) (go o) (map go cs)
      C.Later v e ts b -> C.Later v (go e) (map target ts) (block b)
      C.Replace v e b -> C.Replace v (go e) (block b)
      C.Let n -> C.Let (go n)
      C.Block v b -> C.Block v (block b)

-- | Statements that say the same as others.
stmt :: C.Stmt -> [C.Stmt]
stmt s = case s of
  C.Act v p g@(App "gainControl" [_]) -> [C.Lasting v (w0 "noEnd") p [g]]                    -- control without a term has no end
  C.Fact v (App "controlsIt" [p, o]) -> [C.Lasting v (w0 "always") p [App "gainControl" [o]]]
  C.Fact v (App "playerHas" [p, k]) -> [C.Lasting v (w0 "always") p [App "has" [k]]]
  C.Fact v (App "entersTappedWith" [o@(App "this" []), c]) -> [C.Fact v (App "entersTapped" [o]), C.Fact (v ++ [-2]) (App "entersWith" [o, c])]
  C.Fact v (App "idiomDrawNextUpkeep" []) ->
    [C.Later v (App "atBeginning" [App "stepOf" [w0 "nextTurns", w0 "upkeep"]]) [] [C.Act (v ++ [-2]) (w0 "you") (App "draw" [Num 1])]]
  C.If v (App "while" [c]) x y -> [C.If v c x y]                                             -- a static ability's branch holds while its condition does
  _ -> [s]

-- | There is one thing that this is attached to. "Whenever enchanted creature attacks or blocks" names it for the second
-- half, and no name is needed. (Everything after the trigger already calls it what it is.)
theHost :: Term -> Term
theHost e = put e
  where
    hosts = named e
    named t = case t of { C.As v h@(App "host" _) -> [(v, h)]; C.As _ x -> named x; App _ xs -> concatMap named xs; _ -> [] }
    put t = case t of
      C.As v h | (v, h) `elem` hosts -> h
               | otherwise -> C.As v (put h)
      C.Ref v | Just h <- lookup v hosts -> h
      App f xs -> App f (map put xs)
      C.Some v r k -> C.Some v r (put k)
      C.Every v k -> C.Every v (put k)
      _ -> t

w0 :: String -> Term
w0 f = App f []

go :: Term -> Term
go t = case t of
  App g xs -> rule g (map go xs)
  C.Some v r k -> C.Some v (range r) (go k)
  C.Every v k -> C.Every v (go k)
  C.As v x -> C.As v (go x)
  C.Ability x -> C.Ability (norm x)
  _ -> t

rule :: String -> [Term] -> Term
rule g xs = case (g, xs) of
  -- Numbers: "for each" and "where X is".
  ("getsForEach", [App "change" [x, y], k]) -> App "gets" [App "change" [per k x, per k y]]
  ("entersWithEach", [o, C.Some v (C.Range a b) c, k]) -> App "entersWith" [o, C.Some v (C.Range (per k a) (per k <$> b)) c]
  ("entersWithEqual", [o, c, n]) -> App "entersWith" [o, so n c]
  ("putOnEqual", [c, o, n]) -> App "putOn" [so n c, o]
  ("addManaEqual", [m, n]) -> App "addMana" [App "times" [m, n]]
  ("getsMore", [c]) -> App "gets" [c]
  ("twice", [n]) -> App "times" [Num 2, n]
  ("plusA", [a, b]) -> App "plusQ" [b, a]                                                     -- "that many plus one", "one plus the number of"
  ("opponentsYouHave", []) -> App "numberOf" [w0 "opponent"]
  ("payEnergy", [e]) | Just n <- energy e -> App "payEnergyN" [Num n]
  ("gainAtLeast", [n]) -> App "gainLife" [App "manyOrMore" [n]]
  -- Comparisons.
  ("compared", [s, App o [], n]) | Just f <- lookup o [("atMostC", "statAtMost"), ("atLeastC", "statAtLeast"), ("equalTo", "statIs")] -> App f [s, n]
  ("qAtLeast", [a, b]) -> atLeast a b
  ("qAtMost", [a, b]) -> App "qCompared" [a, w0 "atMostC", b]
  ("lifeAtMost", [p, n]) -> App "qCompared" [App "lifeTotalOf" [p], w0 "atMostC", n]
  ("lifeAtLeast", [p, n]) -> atLeast (App "lifeTotalOf" [p]) n
  ("levelAtLeast", [n]) -> atLeast (w0 "level") n
  ("opponentsAtLeast", [n]) -> atLeast (App "numberOf" [w0 "opponent"]) n
  ("haveTotal", [C.Every _ k, s, n]) -> atLeast (App "total" [s, k]) n
  ("thereAre", [C.Some _ (C.Range n Nothing) k@(App f [_])]) | f `elem` words "cardTypesAmong basicTypesAmong colorsAmong" -> atLeast (App "numberOf" [k]) n
  -- Conditions.
  ("is", [x, k]) -> App "isA" [x, k]
  ("remains", [x, k]) -> App "isA" [x, k]                                                     -- "for as long as this remains tapped"
  ("isntA", [x, k]) -> negated (App "isA" [x, k])
  ("controlsNot", [p, o]) -> negated (App "controls" [p, o])
  ("didNot", [p, d, w]) -> negated (App "did" [p, d, w])
  ("didEver", [p, d]) -> App "did" [p, d, w0 "ever"]
  ("isInPlay", [o]) -> App "isIn" [o, w0 "battlefield"]
  ("sharesWith", [x, t, y]) -> App "isA" [x, App "sharing" [t, y]]
  -- Times.
  ("thisTurnSpan", []) -> w0 "thisTurn"
  ("withinTurn", [e]) -> App "thisTurn" [e]
  ("nextTimeThisTurn", [e]) -> App "nextTime" [App "thisTurn" [e]]
  ("stepOf", [p@(C.Every _ _), s]) -> App "stepOfPlayer" [s, p]
  ("activate", [App "activateBoth" [x, y]]) -> App "activate" [rule "and" [x, y]]
  ("activateBoth", [x, y]) -> App "activate" [rule "and" [x, y]]
  ("castOnly", [x]) -> App "activate" [x]                                                     -- the form of the ability says whether it is cast or activated
  -- Descriptions.
  ("andColor", [x, y]) -> rule "and" [x, y]
  ("orColor", [x, y]) -> App "or" [x, y]
  ("thatIs", [k]) -> k
  ("sameAs", [t, o]) -> App "sharing" [t, o]
  ("with", [App "kwEither" [a, b]]) -> App "or" [App "with" [a], App "with" [b]]
  ("and", _) -> let { (one, ks) = partition theOne (nub (concatMap parts xs)); (other, ks') = partition otherThan ks; (place, ks'') = partition inZone ks' } in case other ++ ks'' ++ place ++ one of { [k] -> k; all_ -> App "and" all_ }   -- "other creatures", "creatures other than this"
  -- Places.
  ("exiled", []) -> w0 "exile"
  ("inZone", [App "battlefield" []]) -> w0 "inPlay"
  ("underWith", [p, e]) -> App "enteringUnder" [e, p]
  ("put", _) -> App "move" xs
  ("castFrom", [o, z]) -> App "cast" [o, App "from" [z]]
  -- What something is or becomes, for as long as the effect lasts. Which old types it keeps follows from the new ones
  -- (rules 205.1a, 205.1b), in the same way for both words. "In addition to its other types" is another form.
  (f, [k]) | f `elem` words "becomesType isType isProp" -> App "becomesAttr" [k]
  ("becomesAlso", [k]) -> App "isAlso" [k]
  (f, [k, s@(App "size" _)]) | f `elem` words "becomesBase isWithBase" -> App "becomes" [s, k]
  ("isSized", [s, k]) -> App "becomes" [s, k]
  -- Tokens.
  ("create", n : t : more) | (ks@(_ : _), rest) <- partition (\x -> case x of { App "with" _ -> True; _ -> False }) more -> App "create" (n : foldl (\y w -> case w of { App _ [k] -> rule "tokenWith" [y, k]; _ -> y }) t ks : rest)
  ("tokenWith", [App "tokenWith" [t, k], k']) -> App "tokenWith" [t, rule "and" [k, k']]
  ("tokenNamed", [App "tokenWith" [t, k], n]) -> App "tokenWith" [App "tokenNamed" [t, n], k]
  -- Damage: whether the prevention is for a turn is said around it.
  ("preventAlways", _) -> App "preventTo" xs
  ("preventAlwaysBy", _) -> App "preventBy" xs
  ("preventToAndByNow", _) -> App "preventToAndBy" xs
  -- Events.
  ("orEvent", _) -> App "or" xs
  ("actAny", _) -> App "act0" xs
  ("choosing1", _) -> App "choose" xs
  _ -> App g xs
  where
    so n = C.Some [] (C.Range n (Just n))
    atLeast a b = App "qCompared" [a, w0 "atLeastC", b]
    negated c = App "not" [c]
    inZone x = case x of { App "inZone" _ -> True; _ -> False }
    otherThan x = case x of { App "otherThan" _ -> True; _ -> False }
    theOne x = case x of { App ('t' : 'h' : 'e' : c : _) [_] -> c /= toLower c; _ -> False }   -- "the sacrificed creature": its description first
    per k n = case n of { Num 0 -> n; Num 1 -> App "numberOf" [k]; _ -> App "times" [n, App "numberOf" [k]] }
    energy e = case e of { App "oneEnergy" [] -> Just 1; App "moreEnergy" [x] -> (+ 1) <$> energy x; _ -> Nothing }

-- | Other phrases with the same meaning.
wordings :: Term -> [Term]
wordings t = [x | x <- others t, nameless (go x) == nameless t]
  where
    -- a phrase made here has no name of its own
    nameless x = case x of { App f xs -> App f (map nameless xs); C.Some _ (C.Range a b) k -> C.Some [] (C.Range (nameless a) (nameless <$> b)) (nameless k); C.Every _ k -> C.Every [] (nameless k); _ -> x }

others :: Term -> [Term]
others t = case t of
  App "gets" [App "change" [x, y]] -> [App "getsForEach" [App "change" [n, m], k] | k <- take 1 (each x ++ each y), Just n <- [only k x], Just m <- [only k y]]
  App "entersWith" [o, C.Some v (C.Range n (Just _)) c] ->
    [App "entersWithEach" [o, C.Some v (C.Range m (Just m)) c, k] | k <- each n, Just m <- [only k n]] ++ [App "entersWithEqual" [o, c, n]]
  App "putOn" [C.Some _ (C.Range n (Just _)) c, o] -> [App "putOnEqual" [c, o, n]]
  App "addMana" [App "times" [m, n]] -> [App "addManaEqual" [m, n]]
  App "times" [Num 2, n] -> [App "twice" [n]]
  App "plusQ" [a, b] -> [App "plusA" [b, a]]
  App "numberOf" [App "opponent" []] -> [w0 "opponentsYouHave"]
  App "payEnergyN" [Num n] | n > 0 -> [App "payEnergy" [iterate (\e -> App "moreEnergy" [e]) (w0 "oneEnergy") !! (n - 1)]]
  App "gainLife" [App "manyOrMore" [n]] -> [App "gainAtLeast" [n]]
  App "statAtMost" [s, n] -> [App "compared" [s, w0 "atMostC", n]]
  App "statAtLeast" [s, n] -> [App "compared" [s, w0 "atLeastC", n]]
  App "statIs" [s, n] -> [App "compared" [s, w0 "equalTo", n]]
  App "qCompared" [a, App o [], b] -> case (o, a) of
    ("atMostC", App "lifeTotalOf" [p]) -> [App "lifeAtMost" [p, b], App "qAtMost" [a, b]]
    ("atMostC", _) -> [App "qAtMost" [a, b]]
    ("atLeastC", App "lifeTotalOf" [p]) -> [App "lifeAtLeast" [p, b], App "qAtLeast" [a, b]]
    ("atLeastC", App "level" []) -> [App "levelAtLeast" [b]]
    ("atLeastC", App "numberOf" [App "opponent" []]) -> [App "opponentsAtLeast" [b]]
    ("atLeastC", App "total" [s, k]) -> [App "haveTotal" [C.Every [] k, s, b], App "qAtLeast" [a, b]]
    ("atLeastC", App "numberOf" [k]) -> [App "thereAre" [C.Some [] (C.Range b Nothing) k], App "qAtLeast" [a, b]]
    ("atLeastC", _) -> [App "qAtLeast" [a, b]]
    _ -> []
  App "isA" [x, App "sharing" [s, y]] -> [App "sharesWith" [x, s, y]]
  App "isA" [x, k] -> [App "is" [x, k], App "remains" [x, k]]
  App "not" [App "isA" [x, k]] -> [App "isntA" [x, k]]
  App "not" [App "controls" [p, o]] -> [App "controlsNot" [p, o]]
  App "not" [App "did" [p, d, w]] -> [App "didNot" [p, d, w]]
  App "did" [p, d, App "ever" []] -> [App "didEver" [p, d]]
  App "isIn" [o, App "battlefield" []] -> [App "isInPlay" [o]]
  App "thisTurn" [] -> [w0 "thisTurnSpan"]
  App "thisTurn" [e] -> [App "withinTurn" [e]]
  App "nextTime" [App "thisTurn" [e]] -> [App "nextTimeThisTurn" [e]]
  App "stepOfPlayer" [s, p] -> [App "stepOf" [p, s]]
  App "activate" [App "and" [x, y]] -> [App "activateBoth" [x, y]]
  App "activate" [x] -> [App "castOnly" [x]]
  App "and" [x, y] -> [App "andColor" [x, y]]
  App "or" [App "with" [a], App "with" [b]] -> [App "with" [App "kwEither" [a, b]]]
  App "or" [x, y] -> [App "orEvent" [x, y], App "orColor" [x, y]]
  App "sharing" [s, o] -> [App "sameAs" [s, o]]
  App "exile" [] -> [w0 "exiled"]
  App "inPlay" [] -> [App "inZone" [w0 "battlefield"]]
  App "enteringUnder" [e, p] -> [App "underWith" [p, e]]
  App "cast" [o, App "from" [z]] -> [App "castFrom" [o, z]]
  App "becomesAttr" [k] -> [App f [k] | f <- words "becomesType isType isProp"]
  App "isAlso" [k] -> [App "becomesAlso" [k]]
  App "becomes" [s, k] -> [App "becomesBase" [k, s], App "isWithBase" [k, s], App "isSized" [s, k]]
  App "preventTo" xs -> [App "preventAlways" xs]
  App "preventBy" xs -> [App "preventAlwaysBy" xs]
  App "preventToAndBy" xs -> [App "preventToAndByNow" xs]
  App "act0" xs -> [App "actAny" xs]
  App "choose" xs -> [App "choosing1" xs]
  _ -> []
  where
    each n = case n of { App "numberOf" [k] -> [k]; App "times" [_, App "numberOf" [k]] -> [k]; _ -> [] }
    -- so many for each of these, if it is for each of these
    only k n = case n of { Num 0 -> Just n; App "numberOf" [j] | j == k -> Just (Num 1); App "times" [m, App "numberOf" [j]] | j == k -> Just m; _ -> Nothing }
