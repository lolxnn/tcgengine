{-# LANGUAGE FlexibleContexts #-}
-- | Exploration: from a program in canonical form back to trees of the grammar, and so to English.
--
-- The grammar's own signatures drive the search: to say a term as a phrase of some category, try the functions of that
-- category whose meaning has the term's head, and say the arguments in turn; then the same for its other wordings
-- (`Wording.hs`). Names become phrases at their first mention and references after it. The search may propose nonsense;
-- the caller compiles every proposal again and keeps the first one that gives back the same IR. So nothing here has to be trusted.
module Back (Grammar, grammar, back, backAll, E (..), showE) where

import Control.Monad (guard, msum, mzero, mplus, zipWithM)
import Control.Monad.State.Strict
import Data.Char (isDigit, isUpper)
import Data.List (inits, isInfixOf, sortOn, tails)
import qualified Data.Map.Strict as M
import qualified PGF
import Core
import Wording (parts, wordings)

data E = E String [E]

showE :: E -> String
showE (E f xs) = unwords (f : [case x of { E _ [] -> showE x; _ -> "(" ++ showE x ++ ")" } | x <- xs])

type Cat = String

-- | Functions by result category; with the head they leave in a program and their number of arguments.
data Grammar = Grammar { wraps :: M.Map Cat [(String, Cat)], heads :: M.Map (Cat, String, Int) [(String, [Cat])], posts :: [(String, String, [Cat])], hosts :: [String], quantities :: [String], hoisting :: Bool }

-- | What is introduced but not yet said, what has been said (with its description), which of it is more than one thing, and who acts.
data St = St { toSay :: M.Map Var (Bool, Range, Term), known :: M.Map Var Term, many :: [Var], me :: Term }
type G = StateT St []

grammar :: PGF.PGF -> Grammar
grammar pgf = Grammar
  { -- wrappers are tried in the order of `transparent`, so that "Many" ("the top three cards") comes before "Equal" ("a number of cards … equal to")
    wraps = M.map (sortOn (\(f, _) -> length (takeWhile (/= f) transparent))) (M.fromListWith (flip (++)) [(r, [(f, a)]) | (f, [a], r) <- fs, f `elem` transparent])
  , heads = M.fromListWith (flip (++)) [((r, h, length as), [(f, as)]) | (f, as, r) <- fs, f `notElem` transparent, h <- low f : [x | (g, x) <- alias, g == f]]
  , posts = [(f, low f, as) | (f, "Kind" : as, "Kind") <- fs]
  , hosts = ["Enchanted", "Equipped"]
    -- the words of computed amounts ("the number of …", "its power"): what "where x is" can define
  , quantities = [low f | (f, _ : _, "Quantity") <- fs, f `notElem` transparent, low f `notElem` ["x", "amount"]]
  , hoisting = False }
  where
    fs = [(PGF.showCId f, [PGF.showCId c | (_, _, t) <- hs, let (_, c, _) = PGF.unType t], PGF.showCId r) | f <- PGF.functions pgf, Just ty <- [PGF.functionType pgf f], let (hs, r, _) = PGF.unType ty]
    transparent = words "KindOf TypedNoun Thing OneType OfType OfSubtype ToObjects ToPlayer PayCost Fixed KwOne Simple Value Many Equal MuchOf MuchEqual TokenLike Lit OfColor SuperAttr NamedCounter When Whenever EachOfThese"
    alias = [("EitherType", "or"), ("AnyOfThree", "or"), ("KwTwo", "and"), ("KwThree", "and"), ("AndTrigger", "or"),
             ("TriggersOnce", "triggersOnceEachTurn"), ("OrDeed", "eitherOf"), ("OrDeed", "or"), ("OneOrOne", "or")]

low :: String -> String
low f = case break (== '_') f of
  (p, _ : w) | p `elem` words "type sub super counter kw kwc kwn kwnc act actn" -> w
  _ -> case f of { c : cs | isUpper c -> toEnum (fromEnum c + 32) : cs; _ -> f }

conj :: [Term] -> Term
conj ts = case ts of { [t] -> t; _ -> App "and" ts }

app0 :: String -> Term
app0 f = App f []

you, this, player_, opponent_ :: Term
you = app0 "you"
this = app0 "this"
player_ = app0 "player"
opponent_ = app0 "opponent"

one :: Range
one = Range (Num 1) (Just (Num 1))

oneOf :: [a] -> G a
oneOf = lift

say :: String -> [G E] -> G E
say f gs = E f <$> sequence gs

-- | The functions of a category with this head and number of arguments.
with_ :: Grammar -> Cat -> String -> Int -> G (String, [Cat])
with_ g cat h n = oneOf (M.findWithDefault [] (cat, h, n) (heads g))

-- Terms -----------------------------------------------------------------------------------------------------

phrase :: Grammar -> [Cat] -> Cat -> Term -> G E
phrase g seen cat t0 = case t0 of
  As v x -> do { e <- phrase g seen cat x; e <$ learn v x }
  _ -> msum (map direct (t0 : wordings t0) ++ [wrapped])
  where
    go = phrase g []
    wrapped = do
      (f, c) <- oneOf (M.findWithDefault [] cat (wraps g))
      guard (c `notElem` seen)
      E f . pure <$> phrase g (cat : seen) c t0
    direct t = special t `mplus` plain t
    plain t = case t of
      Num n | cat == "Int", n >= 0 -> return (E (show n) [])
            | cat == "Count", n == 1 -> return (E "Single" [])
            | cat == "Signed" -> say (if n < 0 then "Minus" else "Plus") [go "Amount" (Num (abs n))]
      App h xs -> do { (f, as) <- with_ g cat h (length xs); E f <$> zipWithM go as xs }
      _ -> mzero
    special t = case (cat, t) of
      ("String", App s@('"' : _) []) -> return (E s [])
      ("ManaSymbols", App s@('{' : _) []) -> mana (symbols s)
      ("Signed", App "minus" [x]) -> say "Minus" [go "Amount" x]
      ("Signed", App "times" [Num n, x]) | n < 0 -> say "Minus" [go "Amount" (if n == -1 then x else App "times" [Num (-n), x])]
      ("Signed", _) -> say "Plus" [go "Amount" t]
      ("Amount", App "x" []) -> return (E "X" [])
      ("Amount", App "amount" [Ref _]) -> return (E "ThatMuch" [])
      ("Amount", App "times" [Num 2, App "amount" [Ref _]]) -> return (E "DoubleThat" [])
      ("Player", App "you" []) -> return (E "YouP" [])
      ("Player", _) -> player t
      ("Damageable", Ref v) -> anyTarget v
      ("Damageable", App "or" [x, p]) -> say "OrAPlayer" [say "A" [go "Kind" x]] <* guard (p == player_)
      ("Damageable", Some v r (App "or" [x, p])) | r == one, p == player_ -> say "OrAPlayer" [say "A" [go "Kind" x]] <* learn v x
      ("Damageable", App "both" [Every _ k, p@(Every _ q)]) -> msum [say "EachAndEach" [go "Kind" k, go "Player" p] <* guard (isPlayer q), say "EachTwo" [go "Kind" k, go "Kind" q]]
      ("Damageable", App "both" [p, o]) -> say "PlayerAnd" [go "Player" p, go "Objects" o]
      ("Objects", _) -> objects t
      ("Text", Ability a) -> quoted g a
      ("Costs", _) -> costs_ (parts t)
      -- what was done this way, the copy, the rest: a leaf of the tree, a name in the program
      (_, App h [Ref _]) | cat `elem` words "Done Quantity Window" -> (\(f, _) -> E f []) <$> with_ g cat h 0
      ("Limit", App "and" [App "inYourTurn" [], App "beforeAttackers" []]) -> return (E "BeforeAttackers" [])
      ("Condition", App "done" [_]) -> msum [return (E "YouDo" []), say "PlayerDoes" [return (E "ThatPlayer" [])], say "PlayerDoes" [return (E "TheyPlayer" [])], say "PlayerDoes" [return (E "APlayer" [])]]
      ("Condition", App "not" [App "done" [_]]) -> msum [return (E "YouDont" []), say "PlayerDoesnt" [return (E "ThatPlayer" [])], say "PlayerDoesnt" [return (E "TheyPlayer" [])]]
      -- "your opponents control eight or more lands": together
      ("Condition", App "thereAre" [Some v n k]) | (a, [e]) <- break (isEvery opponent_) (parts k), not (null a), App "controlledBy" [p] <- e -> do
        q <- go "Player" p
        o <- go "Objects" (Some v n (conj a))
        return (E "Controls" [q, o])
      ("Condition", App "searched" _) -> return (E "SearchedThisWay" [])
      ("Condition", App "and" [x, y]) -> say "AndCond" [go "Condition" x, go "Condition" y]
      ("Condition", App "or" [x, y]) -> say "OrCond" [go "Condition" x, go "Condition" y]
      ("Event", App "done" [_]) -> return (E "DoneSo" [])
      ("Event", App "thisWay" [e, Ref _]) -> say "OnThisWay" [go "Event" e]
      ("Event", App "blocksOrIsBlockedBy" [a, b]) -> say "HappensEither" [go "Objects" a, say "Blocks" [go "Objects" b], say "BecomesBlockedBy" [go "Objects" b]]
      -- "enters or attacks": the same thing both times
      ("Event", App "or" [App h (x : xs), App k (y : ys)]) | again x == again y -> do
        o <- go "Objects" x
        d <- happening h xs
        e <- happening k ys
        return (E "HappensEither" [o, d, e])
      ("Event", App h (x : ys)) | h /= "or" -> msum
        [ do { o <- go "Objects" x; e <- happening h ys; return (E "Happens" [o, e]) }
        , do { p <- go "Player" x; d <- acting x (deed g (App h ys)); return (E "Acts" [p, d]) } ]
      ("Kind", _) -> kind (parts t)
      ("Noun", App "and" (x : xs)) -> say "Which" [go "Attribute" x, phrase g [] "Noun" (conj xs)]
      ("Attribute", App "otherThan" [_]) -> return (E "Other" [])
      ("Noun", App h []) | Just f <- lookup h [("card", "AnyCard"), ("spell", "AnySpell"), ("token", "AnyToken")] -> return (E f [])
      ("Typed", App "and" (App h [] : xs)) | Just f <- lookup h [("card", "CardOf"), ("spell", "SpellOf"), ("token", "TokenOf")] -> say f [go "Types" (conj xs)]
      ("Typed", App "and" (x : xs)) -> msum [say "AlsoSubtype" [go "Subtype" x, go "Typed" (conj xs)], say "AlsoType" [go "CardType" x, go "Typed" (conj xs)]]
      _ -> mzero
    happening h ys = do { (f, as) <- with_ g "EventPred" h (length ys); E f <$> zipWithM go as ys }
    isEvery q y = case y of { App "controlledBy" [Every _ k] -> k == q; _ -> False }
    again x = case x of { Some v _ _ -> Ref v; Every v _ -> Ref v; As v _ -> Ref v; _ -> x }
    isPlayer k = any (`elem` parts k) [player_, opponent_]
    costs_ xs = case xs of { [x] -> say "LastCost" [cost1 x]; x : r -> say "MoreCosts" [cost1 x, costs_ r]; [] -> mzero }
    cost1 x = msum [say "PayCost" [go "ManaSymbols" x], go "Cost" x, say "ActCost" [deed g x]]
    anyTarget v = do
      s <- get
      case M.lookup v (toSay s) of
        Just (True, r, App "or" ks) | [k | App k [] <- ks] == words "creature player planeswalker battle" -> (if r == one then return (E "AnyTarget" []) else case r of { Range (Num 0) (Just n) -> say "EachOfUpTo" [go "Amount" n]; _ -> mzero }) <* spoken v
        Just (True, r, App "or" [x, App "planeswalker" []]) | r == one, Just f <- lookup x [(player_, "PlayerOrPlaneswalker"), (opponent_, "OpponentOrPlaneswalker")] -> E f [] <$ spoken v
        Just (True, r, App "or" [x, p]) | r == one, p == player_ -> say "OrAPlayer" [say "Target" [go "Kind" x]] <* spoken v
        Just (True, r, App "and" [App "otherThan" _, App "or" _]) | r == one -> E "AnyOtherTarget" [] <$ spoken v
        _ -> mzero
    player x = case x of
      Ref v -> do
        s <- get
        case M.lookup v (toSay s) of
          Just (tg, _, k) | Just f <- lookup (tg, k) [((True, player_), "TargetPlayer"), ((True, opponent_), "TargetOpponent"), ((False, opponent_), "AnOpponent"), ((False, player_), "APlayer")] -> E f [] <$ spoken v
          Just _ -> mzero
          Nothing -> msum [return (E "ThatPlayer" []), return (E "TheyPlayer" [])]
      Some v _ k | k == player_ -> E "APlayer" [] <$ learn v k
                 | k == opponent_ -> E "AnOpponent" [] <$ learn v k
      Every v k | k == player_ -> oneOf ["EachPlayer", "AllPlayers"] >>= \f -> E f [] <$ learn v k
                | k == opponent_ -> oneOf ["EachOpponent", "YourOpponents"] >>= \f -> E f [] <$ learn v k
                | App "and" [App "otherThan" _, p] <- k, p == player_ -> E "EachOtherPlayer" [] <$ learn v k
      _ -> mzero
    objects x = case x of
      App "this" [] -> return (E "Self" [])
      App "host" [k] -> oneOf (hosts g) >>= \f -> say f [go "Kind" k]
      App h [Ref _] | h `elem` ["theRest", "theCopy"] -> (\(f, _) -> E f []) <$> with_ g cat h 0
      App "theRest" [d] -> say "TheRestOf" [go "Done" d]
      App "both" [a, b] | a == this, Ref v <- b -> do
        s <- get
        case M.lookup v (toSay s) of
          Just (True, r, k) | r == one -> say "SelfAndTarget" [go "Kind" k] <* spoken v
                            | r == Range (Num 0) (Just (Num 1)), App "otherThan" _ : ks@(_ : _) <- parts k -> say "SelfAndOtherTarget" [go "Kind" (conj ks)] <* spoken v
          _ -> mzero
      App "both" [a, Every _ k] | App "otherThan" [o] : ks@(_ : _) <- parts k, o == again a -> say "AndEachOther" [go "Objects" a, go "Kind" (conj ks)] `mplus` say "AndAll" [go "Objects" a, go "Kind" k]
                                | otherwise -> say "AndAll" [go "Objects" a, go "Kind" k]
      App "both" [Some _ r a, Some _ r' b] | r == one, r' == one -> say "OneAndOne" [go "Kind" a, go "Kind" b]
      App "both" [Ref v, Ref w] -> do
        s <- get
        case (M.lookup v (toSay s), M.lookup w (toSay s)) of
          (Just (True, r, a), Just (True, r', b)) | r == one, r' == one -> say "TargetBoth" [go "Kind" a, go "Kind" b] <* spoken v <* spoken w
          (Just (False, r, a), Just (False, r', b)) | r == one, r' == one -> say "OneAndOne" [go "Kind" a, go "Kind" b] <* spoken v <* spoken w
          _ -> mzero
      -- "the sacrificed creature"
      App "and" ks | App h [Ref _] <- last ks, length ks > 1 -> do { (f, _) <- with_ g cat h 1; say f [go "Noun" (conj (init ks))] }
      Some v r k | r == one, Just j <- selfOr k -> say "SelfOr" [go "Kind" j] <* learn v k
      Some v r k -> quantified False r k <* learn v k
      Every v k | Just j <- selfOr k -> say "SelfAndOthers" [go "Kind" j] <* learns v k
                | App "thisWay" [d] <- last (parts k), ks@(_ : _) <- init (parts k) -> msum ([say "TheMany" [go "Done" d, go "Noun" (conj ks)]] ++ each_ k) <* learns v k
                | otherwise -> msum (each_ k) <* learns v k
      Ref v -> do
        s <- get
        case M.lookup v (toSay s) of
          Just (False, Range a b, App "among" [_]) -> among a b <* spoken v
          Just (tg, r, k) -> quantified tg r k <* spoken v
          Nothing | v `elem` many s -> msum (refer ["They", "It"] ["Those", "ThatOne"] s v)
                  | otherwise -> msum (refer ["It", "They"] ["ThatOne", "Those"] s v)
      _ -> mzero
    refer short long s v = return (E (head short) []) : [say f [go "Noun" n] | Just k <- [M.lookup v (known s)], n <- nouns k, f <- long]
                           ++ [return (E (last short) [])] ++ [say f [go "Noun" (app0 "card")] | f <- long]
    each_ k = [say f [go "Kind" k] | f <- ["Plural", "EachOf", "All", "TheOnes"]]
    selfOr k = case k of { App "or" [a, b] | a == this, App "otherThan" [o] : ks@(_ : _) <- parts b, o == this -> Just (conj ks); _ -> Nothing }
    -- "one of them", "two of those cards"
    among a b = msum ([say "OfThem" [go "Amount" a] | Just a == b] ++ [say f [go "Amount" n, go "Noun" (app0 w)] | (f, n) <- [("OfThose", a) | Just a == b] ++ [("UpToOfThose", m) | a == Num 0, Just m <- [b]], w <- words "card permanent token"])
    nouns k = [y | y@(App (c : _) []) <- parts k, isUpper c || y `elem` map app0 ["card", "permanent", "spell", "token"]]
    quantified tg r k = case (tg, r, parts k) of
      (True, Range (Num 1) (Just (Num 1)), App "otherThan" _ : ks@(_ : _)) -> msum [say "AnotherTarget" [go "Kind" (conj ks)], say "Target" [go "Kind" k]]
      (True, Range (Num 1) (Just (Num 1)), _) -> say "Target" [go "Kind" k]
      (True, Range (Num 0) (Just (Num 1)), App "otherThan" _ : ks@(_ : _)) -> say "UpToOneOther" [go "Kind" (conj ks)]
      (True, Range (Num 0) (Just (Num 1)), _) -> say "UpToOneTarget" [go "Kind" k]
      (True, Range (Num 0) (Just n), _) -> say "UpToTargets" [go "Amount" n, go "Kind" k]
      (True, Range (Num 0) Nothing, _) -> say "AnyNumberTargets" [go "Kind" k]
      (True, Range (Num 1) (Just (Num 2)), _) -> say "OneOrTwoTargetsOf" [go "Kind" k]
      (True, Range (Num 1) (Just (Num 3)), _) -> say "OneToThreeTargetsOf" [go "Kind" k]
      (True, Range a (Just b), _) | a == b -> say "Targets" [go "Amount" a, go "Kind" k]
      (False, Range (Num 1) (Just (Num 1)), App "otherThan" _ : ks@(_ : _)) -> msum [say "Another" [go "Kind" (conj ks)], say "A" [go "Kind" k]]
      (False, Range (Num 1) (Just (Num 1)), [App "or" [a, b]]) -> say "A" [go "Kind" k] `mplus` say "OneOrOne" [go "Kind" a, go "Kind" b]
      (False, Range (Num 1) (Just (Num 1)), _) -> say "A" [go "Kind" k]
      (False, Range (Num 0) (Just (Num 0)), _) -> say "No" [go "Kind" k]
      (False, Range (Num 0) (Just (Num 1)), _) -> say "UpToOne" [go "Kind" k]
      (False, Range (Num 0) (Just n), _) -> msum [say "UpTo" [go "Amount" n, go "Kind" k], say "AtMost" [go "Amount" n, go "Kind" k]]
      (False, Range (Num 0) Nothing, _) -> say "AnyNumber" [go "Kind" k]
      (False, Range a Nothing, _) -> say "AtLeast" [go "Amount" a, go "Kind" k]
      (False, Range a (Just b), _) | a == b -> msum [say "Some" [go "Amount" a, go "Kind" k], say "Exactly" [go "Amount" a, go "Kind" k]]
      _ -> mzero
    -- what is said after the noun is taken off one by one, the last first
    kind xs = case break isOther xs of
      -- "other creatures" before "creatures other than this"
      (a, _ : b) | not (null (a ++ b)) -> msum [peeled isOther xs, say "KindOf" [go "Noun" (conj xs)], peeled (not . isOther) xs]
      _ -> peeled (const False) xs
    isOther x = case x of { App "otherThan" _ -> True; _ -> False }
    peeled kept xs = msum
      [ do { (f, as) <- oneOf [(f, as) | (f, h', as) <- posts g, h' == h, length as == length ys]; k <- go "Kind" (conj (before ++ after)); es <- zipWithM go as ys; return (E f (k : es)) }
      | length xs > 1, (before, x : after) <- reverse (zip (inits xs) (tails xs)), not (kept x), App h ys <- x : wordings x ]
    mana ss = case ss of
      [s] | all isDigit s -> return (E "Generic" [E s []])
          | otherwise -> return (E "Symbol" [E ("mana_" ++ s) []])
      s : r | all isDigit s -> (\e -> E "Generics" [E s [], e]) <$> mana r
            | otherwise -> (\e -> E "Symbols" [E ("mana_" ++ s) [], e]) <$> mana r
      [] -> mzero
    symbols s = case s of { '{' : r -> let (a, b) = break (== '}') r in a : symbols (drop 1 b); _ -> [] }

learn :: Var -> Term -> G ()
learn v k = modify (\s -> s {known = M.insert v k (known s)})

-- | The same for more than one thing.
learns :: Var -> Term -> G ()
learns v k = learn v k >> modify (\s -> s {many = v : many s})

-- | Said for the first time: from here on it is referred to.
spoken :: Var -> G ()
spoken v = modify (\s -> case M.lookup v (toSay s) of { Just (_, r, k) -> s {toSay = M.delete v (toSay s), known = M.insert v k (known s), many = [v | r `notElem` [one, Range (Num 0) (Just (Num 1))]] ++ many s}; _ -> s })

acting :: Term -> G a -> G a
acting p m = do { old <- gets me; modify (\s -> s {me = case p of { Some v _ _ -> Ref v; Every v _ -> Ref v; As v _ -> Ref v; _ -> p }}); x <- m; modify (\s -> s {me = old}); return x }

-- Deeds -----------------------------------------------------------------------------------------------------

deed :: Grammar -> Term -> G E
deed g t = case t of
  App "move" [x, App "exile" []] -> msum [say "Exile" [obj x], fromZone x (\o w -> E "ExileFrom" [o, w])]
  App "reveal" [x] -> fromZone x (\o w -> E "RevealFrom" [o, w]) `mplus` go "Deed" t
  App "move" [x, z] -> msum [from_ x "PutOnto" isAmong >>= with z, from_ x "Return" (not . isAmong) >>= with z, from_ x "PutOnto" (not . isAmong) >>= with z, say "Put" [obj x, go "Zone" z], say "ReturnTo" [obj x, go "Zone" z]]
  App "move" [x, App "exile" [], App "from" [w]] -> say "ExileFrom" [obj x, go "Zone" w]
  App "move" [x, z, App "from" [w]] -> msum [say f [obj x, go "Zone" w, go "Zone" z] | f <- ["Return", "PutOnto"]]
  App "sacrifice" [x] -> do { p <- gets me; lessen x (App "controlledBy" [p]); say "Sacrifice" [obj x] }
  App "discard" [x] -> do { p <- gets me; lessen x (App "inZone" [App "handOf" [p]]); say "Discard" [obj x] }
  App "create" [n, App "tokenWith" [k, w], a@(Ability _)] -> msum [say "CreateWithBoth" [go "Count" n, go "Token" k, go "Keywords" w, go "Text" a], say "CreateWithAbility" [go "Count" n, go "Token" (App "tokenWith" [k, w]), go "Text" a]]
  App "create" [n, k, a@(Ability _)] -> say "CreateWithAbility" [go "Count" n, go "Token" k, go "Text" a]
  App "createCopy" [n, o, App "except" cs] -> say "CreateCopyExcept" [go "Count" n, obj o, property g cs]
  App "copy" [o, App "except" cs] -> say "CopyExcept" [obj o, property g cs]
  App f (App "times" [n, App "numberOf" [k]] : xs) -> say "ForEach" [deed g (App f (n : xs)), go "Kind" k] `mplus` go "Deed" t
  App f (App "numberOf" [k] : xs) -> go "Deed" t `mplus` say "ForEach" [deed g (App f (Num 1 : xs)), go "Kind" k]
  App f (Some v (Range n m) k : xs) | f `elem` ["putOn", "remove"], Just n == m, Just (a, j) <- each n -> say "ForEach" [deed g (App f (Some v (Range a (Just a)) k : xs)), go "Kind" j] `mplus` go "Deed" t
  App f [x] | Just h <- lookup f [("cast", "CastFrom"), ("castFree", "CastFreeFrom"), ("play", "PlayFrom")] -> msum [fromZone x (\o w -> E h [o, w]), go "Deed" t]
  App f [x, App "from" [z]] | Just h <- lookup f [("cast", "CastFrom"), ("castFree", "CastFreeFrom"), ("play", "PlayFrom")] -> say h [obj x, go "Zone" z]
  -- a choice between two deeds
  App f [x@(App _ _), y@(App _ _)] | f `elem` ["or", "eitherOf"] -> say "OrDeed" [deed g x, deed g y]
  _ -> go "Deed" t
  where
    go = phrase g []
    -- "destroy all creatures", but "creatures get +1/+1"
    obj x = case x of { Every v k -> (say "All" [go "Kind" k] <* learns v k) `mplus` go "Objects" x; _ -> go "Objects" x }
    with z e = case e of { E f xs -> (\y -> E f (xs ++ [y])) <$> go "Zone" z }
    each n = case n of { App "numberOf" [k] -> Just (Num 1, k); App "times" [a, App "numberOf" [k]] -> Just (a, k); _ -> Nothing }
    -- the description says where it is: said as where it comes from
    fromZone x f = case x of
      Ref v -> do
        s <- get
        case M.lookup v (toSay s) of
          Just (tg, r, k) | (b, App "inZone" [w] : a) <- break isZone (parts k), not (null (b ++ a)) -> do
            put s {toSay = M.insert v (tg, r, conj (b ++ a)) (toSay s)}
            o <- obj x
            f o <$> go "Zone" w
          _ -> mzero
      _ -> mzero
    from_ x f ok = do { (o, w) <- fromZone x (,); guard (ok w); return (E f [o, w]) }
    isAmong w = case w of { E "Among" _ -> True; _ -> False }
    isZone y = case y of { App "inZone" [_] -> True; _ -> False }
    -- what the verb implies is not said
    lessen x p = case x of
      Ref v -> modify (\s -> case M.lookup v (toSay s) of
        Just (False, r, k) | ks <- without p k, not (null ks) -> s {toSay = M.insert v (False, r, conj ks) (toSay s)}
        _ -> s)
      App "both" xs -> mapM_ (`lessen` p) xs
      _ -> return ()

-- | A description without this part.
without :: Term -> Term -> [Term]
without p k = case parts k of { [App "or" ys] -> [App "or" [conj (filter (/= p) (parts y)) | y <- ys]]; ks -> filter (/= p) ks }

-- | A granted ability, in quotation marks.
quoted :: Grammar -> Ability -> G E
quoted g a = do
  s <- get
  put s {me = you}
  es <- units g a
  put s
  texts [case e of { E "Say" [x] -> x; _ -> e } | e <- es]
  where texts es = case es of { [e] -> return (E "LastSentence" [e]); e : r -> (\x -> E "MoreText" [e, x]) <$> texts r; [] -> mzero }

-- | What changes about a thing, as one property.
property :: Grammar -> [Term] -> G E
property g cs = case cs of
  [App "has" [k], a@(Ability _)] -> say "HasBoth" [go "Keywords" k, go "Text" a]
  [a@(Ability _), b@(Ability _)] -> say "HasTwo" [go "Text" a, go "Text" b]
  [c] -> change c
  _ | App "activatedAbilitiesCantBeActivated" [] <- last cs -> say "AndLocked" [property g (init cs)]
  [c, d] -> say "AndProp" [change c, change d]
  [c, d, e] -> msum [say "Prop3" [change c, change d, change e], say "AndProp" [change c, property g [d, e]], say "AndProp" [property g [c, d], change e]]
  c : ds@(_ : _) -> say "AndProp" [change c, property g ds]
  [] -> mzero
  where
    go = phrase g []
    change c = case c of
      Ability _ -> say "HasAbility" [go "Text" c]
      App "becomesCopy" [o, App "except" ds] -> say "BecomesCopyExcept" [go "Objects" o, property g ds]
      _ -> go "Property" c

-- Statements ------------------------------------------------------------------------------------------------

flat :: [Stmt] -> [Stmt]
flat = concatMap (\s -> case s of { Block _ b -> flat b; _ -> [s] })

-- | A choice is said where what is chosen is first spoken of.
offer :: [Stmt] -> G [Stmt]
offer b = case b of
  Choose v p r k : ss -> modify (\s -> s {toSay = M.insert v (False, r, if p == app0 "chance" then conj (parts k ++ [app0 "atRandom"]) else k) (toSay s)}) >> offer ss
  _ -> return b

-- | One thing done by this player, and what is left.
step :: Grammar -> Term -> [Stmt] -> G (E, [Stmt])
step g p b = case b of
  -- "you choose a card from it": the hand just revealed
  Choose v q r k : ss | q == p, App "revealedBy" [_] <- last (parts k), ks@(_ : _) <- init (parts k) -> do
    modify (\s -> s {toSay = M.insert v (False, r, conj ks) (toSay s)})
    d <- say "ChooseFrom" [phrase g [] "Objects" (Ref v)]
    return (d, ss)
  -- "choose two of them"
  Choose v q (Range a (Just a')) (App "among" [_]) : ss | q == p, a == a' ->
    msum [chosen, do { n <- phrase g [] "Amount" a; learn v (app0 "card"); return (E "ChooseSome" [n], ss) }]
  _ -> chosen
  where
    go = phrase g []
    chosen = offer b >>= done
    done b' = case b' of
      Act _ q (App "searchLibrary" []) : Choose v _ r k : ss | q == p -> searching "Search" [App "libraryOf" [q]] v r k ss
      Act _ q (App "search" zs) : Choose v _ r k : ss | q == p, length zs == 2 -> searching "SearchBoth" zs v r k ss
      Act v q (App "move" [x, a]) : Act _ _ (App "move" [App "theRest" [_], z]) : ss -> msum
        [ do { guard (q == p); e <- say "PutWithRest" [go "Objects" x, go "Zone" a, go "Zone" z]; learn v (app0 "card"); return (e, ss) }, plain b' ]
      _ -> plain b'
    plain b' = case b' of
      Act v q a : ss | q == p -> do { d <- deed g a; result v a; return (d, ss) }
      Later _ w [] [Act v q a] : ss | q == p -> do { d <- deed g a; x <- at w; result v a; return (x d, ss) }
      Lasting _ w q [App "gainControl" [x]] : ss | q == p, Just f <- lookup w [(app0 "noEnd", "GainControl"), (app0 "thisTurn", "GainControlThisTurn")] -> (\e -> (e, ss)) <$> say f [go "Objects" x]
      Times (App "numberOf" [k]) a : ss -> do { (d, r) <- step g p (flat a); guard (null r); n <- go "Kind" k; return (E "ForEach" [d, n], ss) }
      _ -> mzero
    at w = case w of
      App "atBeginning" [s] -> (\e d -> E "AtStep" [d, e]) <$> go "Step" s
      App "endOfCombat" [] -> return (\d -> E "AtEndOfCombat" [d])
      _ -> mzero
    searching f zs v r k ss = do
      let zone = App "inZone" [case zs of { [z] -> z; _ -> App "or" zs }]
      modify (\s -> s {toSay = M.insert v (False, r, conj (without zone k)) (toSay s)})
      d <- say f [go "Objects" (Ref v)]
      return (d, ss)
    result v a = do
      learn v (made a)
      case a of { App f (n : _) | f `elem` words "lookAtTop revealTop exileTop mill create", n /= Num 1 -> learns v (made a); _ -> return () }
    made a = case a of { App f (_ : k : _) | f `elem` ["create", "createCopy"] -> conj [app0 "token", k]; _ -> app0 "card" }

-- | Several things done by one player, as one action: the shortest first.
action :: Grammar -> Term -> [Stmt] -> G (E, [Stmt])
action g p b = do
  (d, ss) <- step g p b
  msum ([return (E "Just" [d], ss)] ++ [do { (a, r) <- action g p ss; f <- oneOf ["Then", "Comma", "AndDo"]; return (E f [d, a], r) } | not (null ss)])

wholeAction :: Grammar -> Term -> [Stmt] -> G E
wholeAction g p b = do { (a, r) <- action g p (flat b); guard (null r); return a }

-- | One clause that says all this.
whole :: Grammar -> [Stmt] -> G E
whole g b = do { (e, r) <- clause g (flat b); guard (null r); return e }

-- | One sentence, and what is left. What is done otherwise is left as a statement of its own.
-- A computed amount that its place cannot hold is said as x, with ", where x is …" (Wording.unlet reads it back), for any
-- statement, so every slot that takes x takes every computed amount. Only in the second search (`backAll`): the first is
-- the same as without it, so what it found before it still finds.
sentence :: Grammar -> [Stmt] -> G (E, [Stmt])
sentence g b = sentenceAsIs g b `mplus` case b of
  s : ss | hoisting g, notLet s, q : _ <- [t | t <- concatMap subterms (stmtTerms s), computed t] -> sentenceAsIs g (Let q : mapTerms (replace q x_) s : ss)
  _ -> mzero
  where
    x_ = App "x" []
    notLet s = case s of { Let _ -> False; _ -> True }
    computed t = case t of { App h (_ : _) -> h `elem` quantities g; _ -> False }

sentenceAsIs :: Grammar -> [Stmt] -> G (E, [Stmt])
sentenceAsIs g b = case b of
  Let x : If _ c a [] : ss -> do { k <- go "Condition" c; e <- whole g a; q <- go "Quantity" x; return (E "IfWhere" [k, e, q], ss) }
  Let x : ss -> do { (c, r) <- clause g ss; q <- go "Quantity" x; return (E "WhereX" [c, q], r) }
  -- "unless they pay"
  May v p pay : If _ (App "not" [App "done" [Ref w]]) a [] : ss | v == w -> msum
    [ do { (e, q, d) <- unless_ p pay a; case d of { E "Just" [x] -> return (E "UnlessDo" [q, x, e], ss); _ -> mzero } }, simple ]
  If _ c a [] : ss | not (isInstead c) -> (\e -> (e, ss)) <$> branch c a
  If _ (App "insteadSame" [c]) [Fact _ (App "deal" [o, n, _])] [] : ss -> do { x <- say "DealSame" [go "Objects" o, go "Amount" n]; k <- go "Condition" c; return (E "InsteadIf" [k, x], ss) }
  If _ (App "instead" [c]) a [] : ss -> do { x <- whole g a; k <- go "Condition" c; return (E "InsteadIf" [k, x], ss) }
  If v c a e : ss -> (if alike c a e then id else flip) mplus (replaced v c a e ss) ((\x -> (x, If v (app0 "otherwise") e [] : ss)) <$> branch c a)
  Lasting v (App h [c]) p cs : ss | Just f <- lookup h [("while", "AsLongAs"), ("forAsLongAs", "ForAsLongAs")] -> do
    k <- go "Condition" c
    e <- msum [whole g [Lasting v (app0 w) p cs] | w <- if h == "while" then ["always"] else ["noEnd", "always"]] `mplus` (case cs of { [App "may" [d]] -> do { q <- go "Player" p; x <- acting p (deed g d); return (E "May" [q, E "Just" [x]]) }; _ -> mzero })
    return (E f [k, e], ss)
  Replace _ e a : ss -> (\x -> (x, ss)) <$> replacing e a
  EachPlayer v k a : ss -> msum [simple, do { p <- go "Player" (Every v k) `mplus` go "Player" (Some v one k); e <- acting (Ref v) (whole g a); return (E "ForEachPlayer" [p, e], ss) }, do { x <- go "Kind" k; learn v k; e <- whole g a; return (E "ForEachThing" [x, e], ss) }]
  Later _ (App "eachTimeThisTurn" [e]) ts a : ss -> do { modify (aimed ts); x <- go "Event" e; s <- body a; return (E "ThisTurnWhenever" [x, s], ss) }
  _ -> simple
  where
    go = phrase g []
    simple = do
      (c, r) <- clause g b
      msum ([return (E "One" [c], r)] ++ [do { (s, r') <- sentence g r; return (E "And" [c, s], r') } | not (null r)])
    -- the deed stands before the condition: what both speak of is named there
    unless_ p pay a = do { e <- whole g a; q <- go "Player" p; d <- acting p (wholeAction g p pay); return (e, q, d) }
              `mplus` do { q <- go "Player" p; d <- acting p (wholeAction g p pay); e <- whole g a; return (e, q, d) }
    body a = do { (x, r) <- sentence g (flat a); guard (null r); return x }
    -- "A. If c, B instead."
    replaced v c a e ss = do { x <- body e; w <- oneOf (["insteadSame" | [Fact _ (App "deal" [_, _, d])] <- [flat a], Fact _ (App "deal" [_, _, d']) : _ <- [flat e], d == d'] ++ ["instead"]); return (x, If v (App w [c]) a [] : ss) }
    isInstead c = case c of { App w _ -> w `elem` ["instead", "insteadSame"]; _ -> False }
    -- "if it's a land card, put it there. Otherwise, put it here": what depends on the thing itself is asked first
    alike c a e = not (about c) && take 1 (map verb (flat a)) == take 1 (map verb (flat e))
    about c = case c of { App "not" [x] -> about x; App h _ -> h `elem` ["isA", "is"]; _ -> False }
    verb x = case x of { Act _ _ (App f _) -> f; Fact _ (App f _) -> f; Lasting {} -> "lasting"; Choose {} -> "choose"; May _ _ b' -> concat (take 1 (map verb (flat b'))); _ -> "" }
    branch c a = msum ([ifs c a] ++ [one_ "Unless" k a | App "not" [k] <- [c]])
    ifs c a = case c of
      App "while" [k] -> ifs k a
      App "yourTurn" [] -> during "DuringYourTurn" a
      App "notYourTurn" [] -> during "DuringOthersTurns" a
      App "forAsLongAs" [k] -> one_ "ForAsLongAs" k a
      _ -> one_ "If" c a `mplus` one_ "AsLongAs" c a
    during f a = (\e -> E f [e]) <$> whole g a
    one_ f k a = do
      (k', x) <- if f == "Unless" then do { y <- body a; c <- go "Condition" k; return (c, y) } else (,) <$> go "Condition" k <*> body a
      case x of
        E "One" [y] -> return (E f [k', y])
        E h [y, z] | h `elem` ["And", "ThenS"], f == "If" -> oneOf [E "IfThen" [k', y, z], E "IfAnd" [k', y, z]]
        _ -> mzero
    replacing e a = case a of
      [Fact _ (App "preventThatDamage" ns)] -> case (e, ns) of
        (App "nextTime" [x], []) -> say "NextTimePrevent" [would x]
        (_, []) -> say "PreventThat" [would e]
        (_, [n]) -> say "PreventSome" [would e, go "Amount" n]
        _ -> mzero
      _ -> case e of
        App "nextTime" [x] -> do { w <- would x; c <- whole g a; return (E "NextTime" [w, c]) }
        _ -> do { w <- would e; c <- whole g a; return (E "Replace" [w, c]) }
    would e = case e of
      App "thisTurn" [x] -> would_ "Now" x
      As v x -> would x <* learn v x
      _ -> would_ "" e
    would_ now e = case e of
      As v x -> would_ now x <* learn v x
      App "damageDealt" [x, y] -> say ("DamageWould" ++ now) [go "DamageSort" x, go "Damageable" y]
      App h (x : ys) -> msum
        [ do { o <- go "Objects" x; (f, as) <- with_ g "EventPred" h (length ys); d <- E f <$> zipWithM go as ys; return (E ("WouldHappen" ++ now) [o, d]) }
        , do { p <- go "Player" x; d <- acting x (deed g (App h ys)); return (E ("WouldDo" ++ now) [p, d]) } ]
      _ -> mzero

-- | These targets are still to be said.
aimed :: [Target] -> St -> St
aimed ts s = s {toSay = M.union (M.fromList [(v, (True, r, k)) | Target v r k <- ts]) (toSay s)}

clause :: Grammar -> [Stmt] -> G (E, [Stmt])
clause g b0 = do
  -- what is chosen from a revealed hand, or from among cards, can be chosen in so many words
  case b0 of { Choose v p r k : ss | p /= you, not (actsNext p ss) -> chooses_ v p r k ss `mplus` offered
             ; Choose _ p _ k : _ | App h [_] <- last (parts k), h `elem` ["revealedBy", "among"] -> doing p b0 `mplus` offered
             ; Choose v p r k : ss -> offered `mplus` chooses_ v p r k ss
             ; _ -> offered }
  where
    -- "target opponent chooses a creature they control"
    chooses_ v p r k ss = do { q <- go "Player" p; modify (\s -> s {toSay = M.insert v (False, r, k) (toSay s)}); o <- acting p (go "Objects" (Ref v)); return (E "Do" [q, E "Just" [E "ChooseTarget" [o]]], ss) }
    actsNext p ss = case dropWhile chooses ss of { Act _ q _ : _ -> p == q; _ -> False }
    offered = do
      b <- offer b0
      case b of
        Act _ _ (App "getEmblem" [a]) : ss -> (\e -> (e, ss)) <$> say "GetEmblem" [go "Text" a]
        Act _ p _ : _ -> doing p b0
        Times _ a : _ | Act _ p _ : _ <- dropWhile chooses (flat a) -> doing p b0
        Later _ _ _ a : _ | Act _ p _ : _ <- dropWhile chooses a -> doing p b0
        Lasting _ w p [App "gainControl" [x]] : ss | w == app0 "always" -> (\e -> (e, ss)) <$> say "ControlsIt" [go "Player" p, go "Objects" x]
                                                   | w `elem` map app0 ["noEnd", "thisTurn"] -> doing p b0
        EachPlayer v k a : ss -> do { p <- go "Player" (Every v k) `mplus` go "Player" (Some v one k); x <- acting (Ref v) (wholeAction g (Ref v) a); return (E "Do" [p, x], ss) }
        May v p a : ss -> do { e <- may v p a; return (e, ss) }
        Fact v a : ss -> do { e <- fact a; learn v (app0 "card"); return (e, ss) }
        Lasting _ w o cs : ss -> (\e -> (e, ss)) <$> lasting w o cs
        _ -> mzero
    chooses s = case s of { Choose {} -> True; _ -> False }
    go = phrase g []
    doing p b = do { q <- go "Player" p; (a, r) <- acting p (action g p b); return (E "Do" [q, a], r) }
    may _ p a = case flat a of
      [Fact _ (App "deal" [o, n, d])] | p == you -> say "MayHaveDeal" [go "Objects" o, go "Amount" n, go "Damageable" d]
      [Fact _ (App "fights" [x, y])] | p == you -> say "MayHaveFight" [go "Objects" x, go "Objects" y]
      [Fact _ (App "assignDamageAsUnblocked" [o])] | p == you -> say "MayHaveBe" [go "Objects" o, return (E "DamageAsUnblocked" [])]
      [Lasting _ w o cs] | p == you, w == app0 "thisTurn", cs /= [] -> say "MayHaveBe" [go "Objects" o, property g cs] `mplus` mine
      _ -> mine `mplus` others
      where
        mine = do { q <- go "Player" p; x <- acting p (wholeAction g p a); return (E "May" [q, x]) }
        -- "you may have that player discard a card"
        others = case dropWhile chooses (flat a) of
          Act _ q _ : _ | q /= p, p == you -> do { x <- go "Player" q; (d, r) <- acting q (step g q (flat a)); guard (null r); return (E "MayHave" [x, d]) }
          _ -> mzero
    fact a = case a of
      App "thisTurn" [x] -> go "Clause" x
      App "deal" [o, App "times" [n, App "numberOf" [k]], d] -> say "DealEach" [go "Objects" o, go "Amount" n, go "Damageable" d, go "Kind" k] `mplus` dealt o (App "times" [n, App "numberOf" [k]]) d
      App "deal" [o, App "numberOf" [k], d] -> dealt o (App "numberOf" [k]) d `mplus` say "DealEach" [go "Objects" o, go "Amount" (Num 1), go "Damageable" d, go "Kind" k]
      App "deal" [o, n, d] -> dealt o n d
      App h (x : ys) -> go "Clause" a `mplus` do { o <- go "Objects" x; (f, as) <- with_ g "EventPred" h (length ys); e <- E f <$> zipWithM go as ys; return (E "Occurs" [o, e]) }
      _ -> go "Clause" a
    dealt o n d = say "Deal" [go "Objects" o, go "Much" n, go "Damageable" d]
    lasting w o cs = case (w, cs) of
      (App "always" [], [App "cannot" [d]]) -> say "PlayerCant" [go "Player" o, deed g d]
      (App "thisTurn" [], [App "cannot" [d]]) -> say "PlayerCantNow" [go "Player" o, deed g d]
      (_, [App "may" [d]]) -> say "MayDuring" [go "Span" w, go "Player" o, deed g d]
      (App "thisTurn" [], [App "baseBecomes" [s, q]]) -> say "BaseBecomes" [go "Objects" o, go "Stat" s, go "Quantity" q]
      (App "always" [], [App "has" [k]]) -> say "Static" [go "Objects" o, property g cs] `mplus` say "PlayerHas" [go "Player" o, go "Keywords" k]
      (App "noEnd" [], [App "has" [k]]) -> msum [say "Gains" [go "Objects" o, go "Keywords" k], say "Static" [go "Objects" o, property g cs]]
      (App h [], _) | Just f <- lookup h [("always", "Static"), ("noEnd", "Static"), ("thisTurn", "ThisTurnly"), ("untilYourNextTurn", "UntilYourNextTurn")] -> say f [go "Objects" o, property g cs]
      _ -> mzero

-- Abilities -------------------------------------------------------------------------------------------------

-- | The units of an ability without modes.
units :: Grammar -> Ability -> G [E]
units g a = case (form a, flat (body a)) of
  (Keyword k, _) -> (\e -> [E "KeywordUnit" [e]]) <$> go "Keyword" k
  (Activated c, [Fact _ (App "becomeLevel" [n])]) -> do { k <- costs g (flat c); m <- go "Amount" n; return [E "ClassLevel" [k, m]] }
  (Triggered e, _) -> do
    modify (aimed (targets a))
    t <- trigger g e
    case gate a of
      [] -> opened (\s -> E "Triggered" [t, s])
      cs -> do { k <- go "Condition" (conj cs); opened (\s -> E "TriggeredIf" [t, k, s]) }
  (Activated c, _) -> do { modify (aimed (targets a)); k <- costs g (flat c); opened (\s -> E "Activated" [k, s]) }
  (_, [Fact _ (App i [])]) | null (gate a), take 5 i == "idiom" -> (\(f, _) -> [E "Say" [E f []]]) <$> with_ g "Ability" i 0
  (AdditionalCost, b) -> case b of
    [May _ p c] | p == you -> do { (d, r) <- step g you (flat c); guard (null r); return [E "Say" [E "AdditionalCostMay" [d]]] }
    _ -> do { (d, r) <- step g you b; guard (null r); return [E "Say" [E "AdditionalCost" [d]]] }
  (AsEnters, b) -> pure . E "Say" . pure <$> entering b
  (AlternativeCost, b) -> msum [instead b, plain_]
  (Unread {}, _) -> mzero   -- nothing to say: its text is kept, but no IR says it
  (f, _) | null (gate a), isPlain f -> plain_
  _ -> mzero
  where
    go = phrase g []
    isPlain f = case f of { Spell -> True; Static -> True; Chapter _ -> True; _ -> False }
    plain_ = do { modify (aimed (targets a)); opened (E "Plain" . pure) }
    opened f = do { e <- if any later_ (take 1 (flat (body a))) then preface f `mplus` sentences g f (body a) else sentences g f (body a) `mplus` preface f; ls <- restrictions g a; return (e ++ ls) }
    later_ s = case s of { Later {} -> True; _ -> False }
    -- "choose target creature": a target named before anything is done
    preface f = case targets a of
      Target v _ _ : _ -> do { o <- go "Objects" (Ref v); (E "Say" [f (E "One" [E "Do" [E "YouP" [], E "Just" [E "ChooseTarget" [o]]]])] :) <$> sentences g (E "Plain" . pure) (body a) }
      [] -> mzero
    instead b = case b of
      [If _ c x []] -> do { k <- go "Condition" c; d <- paid x; return [E "Say" [E "Plain" [E "If" [k, d]]]] }
      _ -> (\d -> [E "Say" [E "Plain" [E "One" [d]]]]) <$> paid b
    paid b = do { (d, r) <- step g you (flat b); guard (null r); return (E "RatherThanCost" [d]) }
    entering b = case b of
      [Act _ p (App "choose" [x])] | p == you -> say "AsEnters" [go "Choosing" x]
      [May _ p c] | p == you, [Fact _ (App "enterAsCopy" (o : more))] <- flat c -> case (o, more) of
                    (Some v _ k, []) -> say "EnterAsCopy" [go "Kind" k] <* learn v k
                    (Some v _ k, [App "except" cs]) -> do { x <- go "Kind" k; learn v k; e <- property g cs; return (E "EnterAsCopyExcept" [x, e]) }
                    (_, []) -> say "EnterAsCopyOf" [go "Objects" o]
                    (_, [App "except" cs]) -> say "EnterAsCopyOfExcept" [go "Objects" o, property g cs]
                    _ -> mzero
                  | p == you -> do { (d, r) <- step g you (flat c); guard (null r); return (E "AsEntersMay" [d]) }
      _ -> mzero

-- | "When ..." or "whenever ...": the first is usual for what happens once.
trigger :: Grammar -> Term -> G E
trigger g e = case e of
  App "atBeginning" [s] -> say "AtBeginning" [go "Step" s]
  App "eachTimeThisTurn" [x] -> say "Whenever" [say "WithinTurn" [go "Event" x]]
  App "or" [x, y] -> usual `mplus` say "AndTrigger" [trigger g x, trigger g y]
  _ -> usual
  where
    go = phrase g []
    usual = msum [say f [ev] | f <- if once then ["When", "Whenever"] else ["Whenever", "When"]]
    once = case e of { App h (x : _) -> (x == this || isHost x) && h `elem` words "enters dies leavesBattlefield" || h `elem` ["done", "thisTurn"]; _ -> False }
    isHost x = case x of { App "host" _ -> True; _ -> False }
    ev = go "Event" e

-- | All that an ability does, the first sentence opened by what stands before it.
sentences :: Grammar -> (E -> E) -> [Stmt] -> G [E]
sentences g f b = case flat b of
  Later _ e ts x : r | later e -> (++) <$> delayed e ts x <*> rest r
  b' -> do { (s, r) <- sentence g b'; (E "Say" [f s] :) <$> rest r }
  where
    later e = case e of { App "eachTimeThisTurn" _ -> False; App "endOfCombat" [] -> False; App "atBeginning" _ -> False; _ -> True }
    rest r = case r of
      [] -> return []
      If _ (App "otherwise" []) x [] : r' -> (++) <$> sentences g (E "Otherwise" . pure) x <*> rest r'
      Later _ e ts x : r' -> msum [(++) <$> delayed e ts x <*> rest r', next r]
      _ -> next r
    next r = do { (s, r') <- sentence g r; (E "Say" [E "Plain" [s]] :) <$> rest r' }
    -- "when you do": with targets of its own
    delayed e ts x = do { modify (aimed ts); t <- trigger g e; sentences g (\s -> E "Triggered" [t, s]) x }

-- | What limits its use. A rule named by a label is said by the label.
restrictions :: Grammar -> Ability -> G [E]
restrictions g a = sequence [say "Say" [say "Restrict" [phrase g [] "Restriction" l]] | l <- limits a, not (labelled l)]
  where labelled l = case l of { App "rule" _ -> True; _ -> False }

costs :: Grammar -> [Stmt] -> G E
costs g c = do
  (k, r) <- cost
  if null r then return (E "LastCost" [k]) else (\x -> E "MoreCosts" [k, x]) <$> costs g r
  where
    cost = case c of
      Act _ _ (App "payMana" [m]) : r -> (\e -> (E "PayCost" [e], r)) <$> phrase g [] "ManaSymbols" m
      Act _ _ x : r | App _ _ <- x -> msum [(\e -> (e, r)) <$> phrase g [] "Cost" x, act]
      _ -> act
    act = (\(d, r) -> (E "ActCost" [d], r)) <$> step g you c

-- | The lines of an ability: its own, and one for each mode.
linesOf :: Grammar -> Ability -> G [[E]]
linesOf g a = case modes a of
  Nothing -> pure <$> units g a
  Just (r, ms) -> do
    guard (null (gate a))
    c <- choice r
    h <- case form a of
      Triggered e -> do { modify (aimed (targets a)); t <- trigger g e; return (E "ModalTriggered" [t, c]) }
      Activated k -> do { modify (aimed (targets a)); x <- costs g (flat k); return (E "ModalActivated" [x, c]) }
      _ -> return (E "ModalUnit" [c])
    ls <- restrictions g a
    (((h : ls) :) <$>) (mapM mode ms)
  where
    choice r = case r of
      Range (Num 1) (Just (Num 2)) -> return (E "ChooseOneOrBoth" [])
      Range (Num 1) Nothing -> return (E "ChooseOneOrMore" [])
      Range n (Just m) | n == m -> say "Choose" [phrase g [] "Amount" n]
      _ -> mzero
    mode (ts, b) = do { modify (aimed ts); sentences g (E "Plain" . pure) b }

-- | Ways to say an ability of a card with these types, best first: its lines, each the units on it. The IR says that this is
-- attached to something; whether that is called enchanted or equipped depends on what this is.
-- | The proposals of `back`, the first n of them, then the first n of those that may say a computed amount as x.
backAll :: Int -> Grammar -> String -> Ability -> [[[E]]]
backAll n g t a = take n (back g t a) ++ take n (back g {hoisting = True} t a)

back :: Grammar -> String -> Ability -> [[[E]]]
back g0 types_ a = evalStateT (linesOf g a) (St M.empty M.empty [] you)
  where g = if "Equipment" `isInfixOf` types_ then g0 {hosts = ["Equipped", "Enchanted"]} else g0
