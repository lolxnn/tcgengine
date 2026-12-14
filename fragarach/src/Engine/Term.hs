{-# LANGUAGE OverloadedStrings #-}
-- | Objects and players, predicates, numbers and conditions, events: one recursive group (an object is
-- described by predicates, which count objects and name events). Part of the engine backend
-- (arch: fragarach.engine).
module Engine.Term where

import Control.Monad (foldM, unless, when)
import Data.Char (isDigit, isUpper, toLower)
import Data.List (intercalate, isPrefixOf, isSuffixOf, partition, sortOn)
import qualified Data.Map.Strict as M
import Data.Maybe (fromMaybe, isJust)
import Data.String (IsString (..))
import Core
import Engine.Base

-- Objects and players ------------------------------------------------------------------------------------------

object :: E -> Term -> C Sx
object e t = case t of
  Ref v | v `elem` amounts e || (M.member v (done_ e) && v `notElem` sets e) -> Left "object that is an amount"
        | otherwise -> return (ref e v)
  App "this" [] -> return (fromMaybe "this" (M.lookup [] (sub e)))
  App "itself" [] -> return "it"
  App "host" _ -> return (L ["enchanted"])
  App f [x] | f `elem` ["among", "theCopy"] || f `elem` said -> object e x
  App "exiledWithSelf" [] -> return "(linked)"
  App "and" _ -> set e t
  App "both" [a, b] | not (any playerish [a, b]) -> (\x y -> L ["union", x, y]) <$> object e a <*> object e b
  Every v k -> do { when (used e v) (Left "name inside every"); set e k }
  _ -> players e t

-- | "The sacrificed creature": what was done with it is how it is called.
said :: [String]
said = ["theSacrificed", "theDiscarded", "theExiled", "theRevealed", "theDestroyed", "theMilled"]

-- | Does this stand for any number of objects? Where one is needed, the engine wants a loop or a sum over them.
manifold :: E -> Term -> Bool
manifold e t = case t of
  Ref v -> v `elem` sets e
  App "and" xs -> any (manifold e) xs
  App f [x] | f `elem` ("among" : "theCopy" : said) -> manifold e x
  Every _ _ -> True
  App "both" _ -> True
  App "exiledWithSelf" [] -> True
  _ -> False

playerish :: Term -> Bool
playerish t = case t of
  Every _ k -> playerish k
  Some _ _ k -> playerish k
  App f _ -> f `elem` ["player", "opponent", "you", "controllerOf", "ownerOf", "defendingPlayer"]
  _ -> False

-- | One or several players.
players :: E -> Term -> C Sx
players e t = case t of
  App "you" [] -> return "you"
  App "opponent" [] -> return (L ["opponents"])
  App "player" [] -> return (L ["players"])
  App "defendingPlayer" [] -> return (L ("defending-player" : maybe [] (: []) (attacker e)))
  App "activePlayer" [] -> return (L ["active-player"])
  App "controllerOf" [x] | not (manifold e x) -> (\y -> L ["controller-of", y]) <$> object e x
  App "ownerOf" [x] | not (manifold e x) -> (\y -> L ["owner-of", y]) <$> object e x
  App "otherThan" _ -> no "player" t
  Ref v -> return (ref e v)
  Some v _ k | not (used e v) -> players e k
  Every v k | not (used e v) -> players e k
  _ -> no "object" t

-- | The object as it is moved: where the game has moved it already, its new self (400.7).
moving :: E -> Term -> C Sx
moving e t = case t of
  Ref v | Just s <- M.lookup v (gone e) -> return s
  App "this" [] | Just s <- goneThis e -> return s
  App "host" _ | Just s <- goneHost e -> return s
  -- "under its owner's control": the name is the owner's, and the engine says it for all of them at once
  Every _ k -> set e k
  _ -> object e t

conjuncts :: Term -> [Term]
conjuncts t = case t of { App "and" xs -> concatMap conjuncts xs; _ -> [t] }

-- | A set of objects or players, from its description: the zone it is in and the rest of it.
set :: E -> Term -> C Sx
set e kind
  | [p] <- cs, playerish p = players e p
  | App "or" xs <- kind, any playerish xs = targetsOr xs
  | App "spell" [] `elem` cs, null zoned = do { p <- preds e (filter (/= App "spell" []) cs); return (L ("spells" : some p)) }
  | [z] <- zoned = inside z [c | c <- cs, c /= z]
  | App "exiledWithSelf" [] `elem` cs = do
      p <- cardPreds e [c | c <- cs, c /= App "exiledWithSelf" []]
      return (if p == "any" then "(linked)" else L ["objects", "exile", conj [L ["is", "(linked)"], p]])
  | [w] <- way, Ref v <- wayOf w = do
      let rest = [c | c <- cs, c /= w, c /= App "card" [], c /= App "permanent" []]
      if null rest then return (fromMaybe (ref e v) (M.lookup v (whole e))) else narrowed v rest
  | App "card" [] `elem` cs = Left "cards without a zone"
  | null zoned, null way = do { p <- preds e cs; return (L ("permanents" : some p)) }
  | otherwise = Left "two zones"
  where
    cs = conjuncts kind
    zoned = [c | c@(App "inZone" [_]) <- cs] ++ [c | c@(App "among" [_]) <- cs]
    way = [c | c@(App "thisWay" [App p [_]]) <- cs, p `elem` ["exiledP", "revealedP", "milledP", "destroyedP", "sacrificedP", "discardedP", "tappedP"]] ++ [c | c@(App f [_]) <- cs, f `elem` said]
    wayOf w = case w of { App "thisWay" [App _ [x]] -> x; App _ [x] -> x; _ -> w }
    some p = [p | p /= "any"]
    cards_ = filter (/= App "card" [])
    inside z rest = case z of
      App "among" [x] -> inAmong x rest
      App "inZone" [w] -> case w of
        App "handOf" [p] -> owned "hand" p rest
        App "graveyardOf" [p] -> owned "graveyard" p rest
        App "libraryOf" [p] -> owned "library" p rest
        App "aGraveyard" [] -> do { p <- cardPreds e rest; return (L (["objects", "graveyard"] ++ some p)) }
        App "exile" [] -> do { p <- cardPreds e rest; return (L (["objects", "exile"] ++ some p)) }
        App "among" [x] -> inAmong x rest
        _ -> no "zone" w
      _ -> no "zone" z
    owned z p rest = do { o <- players e p; q <- cardPreds e rest; return (L (["cards-in", o, z] ++ some q)) }
    inAmong x rest = case x of
      Ref v | null (cards_ rest) -> object e x
            | otherwise -> narrowed v rest
      Every _ k | null (cards_ rest) -> set e k
      _ -> no "among" x
    narrowed v rest = case M.lookup v (zones e) of
      Just z -> do { p <- cardPreds e rest; return (L ["objects", z, conj [L ["is", fromMaybe (ref e v) (M.lookup v (whole e))], p]]) }
      Nothing -> Left "cards from an unknown zone"
    targetsOr xs
      | all (`elem` map atom ["creature", "player", "planeswalker", "battle"]) xs, length xs == 4 = return "any-target"
      | otherwise = do
          let (ps, os) = partition playerish xs
          o <- mapM (pred1 e) os
          p <- mapM (players e) ps
          case p of
            [L ["players"]] -> return (L ["players-or", L ["permanents", disj o]])
            [q] -> return (L ["players-or", L ["permanents", disj o], q])
            _ -> Left "two kinds of players"

atom :: String -> Term
atom f = App f []

conj, disj :: [Sx] -> Sx
conj xs = case sortOn rank (concatMap flat xs) of { [] -> "any"; [x] -> x; ys -> L ("and" : ys) }
  where
    flat x = case x of { L (A "and" : ys) -> ys; A "any" -> []; _ -> [x] }
    -- the order in which the engine's cards are written: types, what they are called, the rest, whose they are
    rank :: Sx -> Int
    rank x = case x of
      L (A "is" : _) -> 0
      A "spell" -> 0
      A t | t `elem` map (map toLower) typeWords -> 1
      L [A "supertype", _] -> 2
      L [A "subtype", _] -> 3
      A "other" -> 5
      L [A "controlled-by", _] -> 6
      _ -> 4
disj [x] = x
disj xs = L ("or" : xs)

-- Predicates ---------------------------------------------------------------------------------------------------

preds, cardPreds :: E -> [Term] -> C Sx
preds e cs = conj <$> mapM (pred1 e) cs
cardPreds e cs = conj <$> mapM one [c | c <- cs, c /= atom "card"]
  where one c -- "another card" is not the one this has just become
              | c == App "otherThan" [App "this" []], Just s <- goneThis e = return (conj ["other", neg (L ["is", s])])
              | c == atom "permanent" = return (L ("or" : map A ["artifact", "creature", "enchantment", "planeswalker", "land", "battle"]))
              | otherwise = pred1 e c

typeWords, superWords, colorWords :: [String]
typeWords = ["Artifact", "Battle", "Creature", "Enchantment", "Instant", "Kindred", "Land", "Planeswalker", "Sorcery"]
superWords = ["Basic", "Legendary", "Snow", "World"]
colorWords = ["white", "blue", "black", "red", "green"]

lower :: String -> Sx
lower = A . map (\c -> if c `elem` ['_', ' '] then '-' else toLower c)

word :: String -> Sx
word w | w `elem` typeWords = lower w
       | w `elem` superWords = L ["supertype", lower w]
       | otherwise = L ["subtype", lower w]

colour :: String -> Sx
colour c | c `elem` colorWords = L ["color", A c]
         | otherwise = A c

pred1 :: E -> Term -> C Sx
pred1 e t = case t of
  App "and" xs -> conj <$> mapM (pred1 e) xs
  App "or" xs -> disj <$> mapM (pred1 e) xs
  App "not" [x] -> neg <$> pred1 e x
  App f [] | isUpper (head f) -> return (word f)
           | f `elem` colorWords -> return (colour f)
           | f `elem` ["creature", "planeswalker", "battle", "colorless", "multicolored", "monocolored", "token", "tapped", "untapped", "attacking", "blocking", "unblocked", "modified", "enchanted", "equipped", "saddled", "commander", "transformed"] -> return (A f)
           | f `elem` ["permanent", "spell", "card", "inPlay", "ofTheirChoice"] -> return "any"
  App "this" [] -> return (L ["is", "this"])
  App "host" _ -> return (L ["is", L ["enchanted"]])
  Ref _ -> (\x -> L ["is", x]) <$> object e t
  App "nontoken" [] -> return (neg "token")
  App "historic" [] -> return (L ["or", "artifact", L ["supertype", "legendary"], L ["subtype", "saga"]])
  App "attackingOrBlocking" [] -> return (L ["or", "attacking", "blocking"])
  App "nonType" [x] -> neg <$> pred1 e x
  App "nonSubtype" [x] -> neg <$> pred1 e x
  App "nonSuper" [x] -> neg <$> pred1 e x
  App "nonColor" [x] -> neg <$> pred1 e x
  App "andColor" [a, b] -> (\x y -> conj [x, y]) <$> pred1 e a <*> pred1 e b
  App "orColor" [a, b] -> (\x y -> L ["or", x, y]) <$> pred1 e a <*> pred1 e b
  App "controlledBy" [p] -> (\x -> L ["controlled-by", x]) <$> players e p
  App "castBy" [p] -> (\x -> L ["controlled-by", x]) <$> players e p
  App "notControlledBy" [p] -> (\x -> neg (L ["controlled-by", x])) <$> players e p
  App "ownedBy" [p] -> (\x -> L ["owned-by", x]) <$> players e p
  App "otherThan" [App "this" []] -> return "other"
  App "otherThan" [x] -> (\y -> neg (L ["is", y])) <$> object e x
  App "is" [x] -> (\y -> L ["is", y]) <$> object e x
  App "with" [k] -> hasKeyword k
  App "without" [k] -> neg <$> hasKeyword k
  App "statAtMost" [s, n] -> measure s "<=" n
  App "statAtLeast" [s, n] -> measure s ">=" n
  App "statIs" [s, n] -> measure s "=" n
  App "compared" [s, App "lessThan" [], n] -> measure s "<" n
  App "compared" [s, App "greaterThan" [], n] -> measure s ">" n
  App "withOn" [Some _ r (App "counters" [k])] | Just (o, n) <- bound r -> do { c <- counter k; q <- number e n; return (L ["counters", c, A o, q]) }
  App "withOn" [Some _ (Range (Num 0) (Just (Num 0))) (App "anyCounters" [])] -> return (neg (L ["counters", "any", ">=", "1"]))
  App "withOn" [Some _ r (App "anyCounters" [])] | Just (o, n) <- bound r -> (\q -> L ["counters", "any", A o, q]) <$> number e n
  App "thatDid" [App "isDealtDamage" [], App "thisTurnW" []] -> return "damaged-this-turn"
  App "thatDid" [App "putThereFrom" [App "battlefield" []], App "thisTurnW" []] -> return (L ["arrived-this-turn", ":from", "battlefield"])
  App "thatDid" [App "enters" [], App "thisTurnW" []] -> return (L ["arrived-this-turn"])
  App "ofChosenType" [Ref _] -> return (L ["subtype-value", L ["chosen"]])
  App "named" [App "\"~\"" []] -> return (L ["name", quote (title_ e)])
  App "named" [App s []] | take 1 s == "\"" -> return (L ["name", A s])
  App "targeting" [x] -> case x of
    App "this" [] -> return (L ["targets", L ["is", "this"]])
    Some v _ k | not (used e v), not (playerish k) -> (\p -> L ["targets", p]) <$> preds e (conjuncts k)
               | not (used e v) -> (\p -> L ["targets-player", p]) <$> players e k
    App "you" [] -> return (L ["targets-player", "you"])
    _ -> no "targeting" x
  _ -> no "description" t
  where
    hasKeyword k = case k of { App f [] -> return (L ["has", lower f]); _ -> no "with" k }
    measure s op n = (\x m -> L [x, A op, m]) <$> stat s <*> number e n

neg :: Sx -> Sx
neg x = case x of
  L [A ">=", a, b] -> L ["<", a, b]
  L [A ">", a, A "0"] -> L ["=", a, "0"]
  L [A "<=", a, b] -> L [">", a, b]
  L [A "not", y] -> y
  _ -> L ["not", x]

quote :: String -> Sx
quote s = A ("\"" ++ s ++ "\"")

stat :: Term -> C Sx
stat s = case s of
  App "powerS" [] -> return "power"
  App "toughnessS" [] -> return "toughness"
  App "manaValueS" [] -> return "mana-value"
  _ -> no "measure" s

-- | What a range asks for, as a comparison. A single one is at least one.
bound :: Range -> Maybe (String, Term)
bound r = case r of
  Range (Num 1) (Just (Num 1)) -> Just (">=", Num 1)
  Range a (Just b) | a == b -> Just ("=", a)
  Range (Num 0) (Just b) -> Just ("<=", b)
  Range a Nothing -> Just (">=", a)
  _ -> Nothing

counter :: Term -> C Sx
counter k = case k of
  App "pTCounter" [App "change" [Num a, Num b]] -> return (A (signed b a ++ "/" ++ signed a b))
  App f [] -> return (lower f)
  _ -> no "counter" k
  where signed other n | n < 0 = show n                -- -0/-1, +1/+0: a zero has the sign of its neighbour
                       | n == 0 && other < 0 = "-0"
                       | otherwise = '+' : show n

-- Numbers and conditions ---------------------------------------------------------------------------------------

number :: E -> Term -> C Sx
number e t = case t of
  Num n -> return (A (show n))
  App "x" [] -> return (fromMaybe "x" (ex e))
  -- what is a number already
  App "numberOf" [k@(App f _)] | f `elem` ["colorsSpent", "timesKicked", "cardTypesAmong"] -> number e k
  App "numberOf" [k] | (App "counters" [c] : more) <- conjuncts k, [App "onObject" [o]] <- more -> (\x y -> L ["counters", x, y]) <$> object e o <*> counter c
                     | [App "thatDid" [App ev [], App "thisTurnW" []]] <- [c | c@(App "thatDid" _) <- conjuncts k], ev /= "isDealtDamage" -> do
                         es <- event e (App ev [Some [-1] (Range (Num 1) (Just (Num 1))) (App "and" [c | c <- conjuncts k, headOf c /= "thatDid"])])
                         case es of { [T {pattern_ = p, several = False}] -> return (L ["this-turn", p]); _ -> Left "past event" }
                     | otherwise -> (\s -> L ["count", s]) <$> set e k
  App "statOf" [s, o] | manifold e o -> (\x y -> L ["sum-over", "o", y, L [x, "o"]]) <$> stat s <*> object e o
                      | otherwise -> (\x y -> L [x, y]) <$> stat s <*> object e o
  App "colorsSpent" [o] -> (\x -> L ["colors-spent", x]) <$> object e o
  App "timesKicked" [App "this" []] -> return (L ["times-kicked"])
  App "times" [a, b] -> op "*" a b
  App "plusQ" [a, b] -> op "+" a b
  App "plusA" [a, b] -> op "+" a b
  App "minus" [a] -> (\x -> case x of { A s | all isDigit s -> A ('-' : s); _ -> L ["-", "0", x] }) <$> number e a
  App "amount" [Ref v] | v `elem` amounts e -> return (ref e v)
                       | otherwise -> Left "amount of something"
  App "greatest" [s, k] -> do { m <- stat s; c <- set e k; return (L ["max-over", "o", c, L [m, "o"]]) }
  App "cardTypesAmong" [k] -> (\s -> L ["card-types-among", s]) <$> set e k
  App f [p] | f `elem` ["lifeOf", "lifeTotalOf"], single p -> (\x -> L ["life", x]) <$> players e p
  App "total" [s, k] -> (\x y -> L ["sum-over", "o", y, L [x, "o"]]) <$> stat s <*> set e k
  _ -> no "number" t
  where
    op f a b = (\x y -> L [f, x, y]) <$> number e a <*> number e b
    single p = case p of { App "you" [] -> True; Ref _ -> True; App f [_] -> f `elem` ["controllerOf", "ownerOf"]; _ -> False }

-- | There are this many of these.
thereBe :: E -> Range -> C Sx -> C Sx
thereBe e r c = case r of
  Range (Num 1) (Just (Num 1)) -> (\s -> L ["exists", s]) <$> c
  Range (Num 0) (Just (Num 0)) -> (\s -> neg (L ["exists", s])) <$> c
  _ | Just (o, n) <- bound r -> (\s m -> L [A o, L ["count", s], m]) <$> c <*> number e n
    | otherwise -> Left "range"

condition :: E -> Term -> C Sx
condition e t = case t of
  App "not" [c] -> neg <$> condition e c
  App "and" cs -> L . ("and" :) <$> mapM (condition e) cs
  App "andCond" cs -> L . ("and" :) <$> mapM (condition e) cs
  App "orCond" cs -> L . ("or" :) <$> mapM (condition e) cs
  App "or" cs -> L . ("or" :) <$> mapM (condition e) cs
  App "while" [c] -> condition e c
  App "yourTurn" [] -> return (L ["your-turn"])
  App "kicked" [App "this" []] -> return (L ["kicked"])
  App "done" [Ref v] | Just s <- M.lookup v (done_ e) -> return s
  App "did" [App "you" [], App "cast" [App "this" [], App "from" [App "handOf" [App "you" []]]], App "ever" []] -> return (L ["holds", "this", L ["cast-from", "hand"]])
  App "qCompared" [App "lifeTotalOf" [p@(Some _ _ _)], App o [], n] | Just f <- lookup o signs -> ofEach p (\q -> (\m -> L [A f, L ["life", q], m]) <$> number e n)
  App "qCompared" [a, App o [], b] | Just f <- lookup o signs -> (\x y -> L [A f, x, y]) <$> number e a <*> number e b
  App "controls" [p, Some _ r k] -> ofEach p (\q -> thereBe e r (controlled q k))
  App "thereAre" [Some _ r (App "cardTypesAmong" [k])] | Just (o, n) <- bound r -> (\s m -> L [A o, L ["card-types-among", s], m]) <$> set e k <*> number e n
  App "thereAre" [Some _ r k] -> thereBe e r (set e k)
  App "hasThings" [p, Some _ r (App "counters" [c])] | Just (o, n) <- bound r -> ofEach p (\q -> do { k <- counter c; m <- number e n; return (L [A o, L ["counters", q, k], m]) })
  App "hasThings" [p, Some _ r k] | App "inHand" [] `elem` conjuncts k -> ofEach p (\q -> thereBe e r (do { c <- cardPreds e (filter (/= atom "inHand") (conjuncts k)); return (L (["cards-in", q, "hand"] ++ [c | c /= "any"])) }))
  App "hasOn" [o, Some _ r (App "counters" [c])] | Just (f, n) <- bound r -> do { x <- object e o; k <- counter c; m <- number e n; return (L [A f, L ["counters", x, k], m]) }
  App "isA" [o, k] | manifold e o -> do
    x <- object e o
    p <- cardPreds e (conjuncts k)
    let z = case o of { Ref v -> M.lookup v (zones e); _ -> Nothing }
        here = conj [L ["is", x], p]
    return (L ["exists", case z of { Just w | w /= "battlefield" -> L ["objects", w, here]; _ -> L ["permanents", here] }])
  App "isA" [o, k] -> (\x p -> L [holds x, x, p]) <$> object e o <*> cardPreds e (conjuncts k)
  App "is" [o, k] -> (\x p -> L [holds x, x, p]) <$> object e o <*> pred1 e k
  App "happened" [x, App ev [], w] -> past ev [] x w
  App "happened" [x, App "underControl" [App ev [], App "you" []], w] -> past ev [App "controlledBy" [App "you" []]] x w
  App "did" [p, App ev xs, w] -> do { f <- time w; (o, n, ps) <- tally (App ev (p : xs)); return (L [A o, L [f, ps], A n]) }
  _ -> no "condition" t
  where
    signs = [("lessThan", "<"), ("atMostC", "<="), ("equalTo", "="), ("atLeastC", ">="), ("greaterThan", ">")]
    -- this may have left before its ability resolves; then it is asked as it last was (608.2h)
    holds x = if x == "this" && resolving e then "was" else "holds"
    controlled q k = case set e k of
      Right (L ["permanents"]) -> Right (L ["permanents", L ["controlled-by", q]])
      Right (L ["permanents", p]) -> Right (L ["permanents", conj [p, L ["controlled-by", q]]])
      Right _ -> Left "controls outside the battlefield"
      Left m -> Left m
    ofEach p f = case p of
      Some _ _ k -> do { s <- players e k; c <- f "q"; return (L ["some-player", "q", s, c]) }
      _ -> players e p >>= f
    time w = case w of { App "thisTurnW" [] -> return "this-turn"; App "lastTurnW" [] -> return "last-turn"; _ -> no "time" w }
    past ev more x w = do
      f <- time w
      let (x', op, n) = case x of
            Some v r k -> (Some v (Range (Num 1) (Just (Num 1))) (App "and" (conjuncts k ++ more)), fmap fst b, fmap snd b) where b = if r == Range (Num 1) (Just (Num 1)) then Just (">", Num 0) else bound r
            _ -> (x, Just ">", Just (Num 0))
      case (op, n) of
        (Just o, Just m) -> do { (_, _, p) <- tally (App ev [x']); k <- number e m; return (L [A o, L [f, p], k]) }
        _ -> Left "range"
    tally ev = case ev of
      App "attack" [p] -> do { q <- players e p; return (">", "0", L ["attacks", "_", L ["controlled-by", q]]) }
      _ -> do
        es <- event e ev
        case es of
          [T {pattern_ = p@(L (A f : _)), several = False}] | f /= "step-begins" -> return (">", "0" :: String, p)
          _ -> Left "past event"

-- Events -------------------------------------------------------------------------------------------------------

-- | An event pattern, the options its ability needs, and what the names in it mean.
data T = T { pattern_ :: Sx, several :: Bool, opts :: [Sx], env_ :: E }

event :: E -> Term -> C [T]
event e t = case t of
  -- "whenever ~ or another Spirit dies or attacks": what is said once is meant in each
  App "or" (x : xs) -> concat <$> mapM (event e) (x : map (again (subjects x)) xs)
  As v x | not (used e v) -> event e x
  App "while" [x, c] -> event e x >>= mapM (provided (\e' -> condition e' c))
  App "inTurnOf" [x, App "you" []] -> event e x >>= mapM (provided (const (return (L ["your-turn"]))))
  App "inTurnOf" [x, Some v _ (App "opponent" [])] | not (used e v) -> event e x >>= mapM (provided (const (return (neg (L ["your-turn"])))))
  App "leavesGraveyardOf" [Some v r k, p] | not (used e v) -> do
    q <- players e p
    c <- cardPreds e (conjuncts k)
    one e ["moves", "_", conj [c, L ["owned-by", q]], ":from", "graveyard"] (r == Range (Num 1) Nothing) []
  App "becomesTarget" [x] -> subject x "becomes-target" []
  App "becomesTarget" [x, Some v _ k] -> do
    p <- preds e [c | c <- conjuncts k, c /= atom "spellOrAbility"]
    b <- return (if App "spell" [] `elem` conjuncts k then conj ["spell", p] else p)
    subject x "becomes-target" [":by", L [A (name e v), b]]
  App "dealsAny" [x, d] -> do
    (n, p, _, e') <- described x
    m <- case d of { App "combatDamage" [] -> return [":combat"]; App "anyDamage" [] -> return []; _ -> no "damage" d }
    one e' (["dealt-damage", ":source", L [n, p]] ++ m) True []
  App "underControl" [App f [Some v r k], App "you" []] -> event e (App f [Some v r (App "and" (conjuncts k ++ [App "controlledBy" [App "you" []]]))])
  App "enters" [x] -> subject x "enters" []
  App "dies" [x] -> leaving x "dies" []
  App "toAGraveyard" [x] -> leaving x "moves" [":from", "battlefield", ":to", "graveyard"]
  App "leavesBattlefield" [x] -> subject x "moves" [":from", "battlefield"]
  App "attacks" [x] -> attacking x []
  App "attacksAlone" [x] -> attacking x [":alone"]
  App "blocks" [x] -> subject x "blocks" []
  App "becomesBlocked" [x] -> subject x "becomes-blocked" []
  App "becomesTapped" [x] -> subject x "becomes-tapped" []
  App "becomesUntapped" [x] -> subject x "untaps" []
  App "turnedFaceUp" [x] -> subject x "turned-face-up" []
  App "attack" [App "you" []] -> one e ["attacks", "_", L ["controlled-by", "you"]] True []
  App "attackWith" [App "you" [], Some v (Range (Num 1) Nothing) k] | not (used e v) -> do { p <- preds e (conjuncts k); one e ["attacks", "_", conj [p, L ["controlled-by", "you"]]] True [] }
  App "sacrifice" [p, Some v r k] | single r -> do { q <- players e p; c <- preds e (conjuncts k); one e ["sacrificed", A (name e v), conj [c, L ["controlled-by", q]]] False [] }
  App "discard" [p, Some v r k] | single r -> do
    (q, e') <- owner p v
    c <- cardPreds e (conjuncts k)
    one e' ["discarded", A (named v p), conj [c, L ["owned-by", q]]] False []
  App "cast" [App "you" [], App "this" []] -> one e ["casts", "_", L ["is", "this"], ":by", "you"] False [":zone", "stack"]
  App "cast" [p, Some v r k] | single r -> do { c <- cardPreds e (conjuncts k); (b, e') <- by p; one e' (["casts", A (name e v), c] ++ b) False [] }
  App "everyTurn" [App "cast" [p, App "nthOf" [n, _, App "spell" []]]] -> do { (b, e') <- by p; k <- nth n; one e' (["casts", "_", "any"] ++ b) False [":nth", k] }
  App "everyTurn" [App "drawNth" [p, n]] -> do { (b, e') <- who p; k <- nth n; one e' ("draws" : b) False [":nth", k] }
  App "draw" [p, Num 1] -> do { (b, e') <- who p; one e' ("draws" : b) False [] }
  App "gainAnyLife" [p] -> do { (b, e') <- who p; one e' ("gains-life" : b) False [] }
  App "loseAnyLife" [p] -> do { (b, e') <- who p; one e' ("loses-life" : b) False [] }
  -- a cycled card is in the graveyard by then, or in exile where something sends it there
  App "cycle" [App "you" [], App "this" []] -> concat <$> mapM (\z -> one e ["cycles", "_", L ["is", "this"]] False [":zone", z]) ["graveyard", "exile"]
  App "atBeginning" [App "stepOfPlayer" [s, w]] -> event e (App "atBeginning" [App "stepOf" [w, s]])
  App "atBeginning" [App "stepOf" [w, s]] -> do { k <- step s; (o, e') <- whose w; one e' (["step-begins", k] ++ o) False [] }
  App "endOfCombat" [] -> one e ["step-begins", "end-of-combat"] False []
  App f [x, y] | Just more <- lookup f [("dealsCombatDamage", [":combat"]), ("dealsDamage", []), ("dealsNoncombat", [":noncombat"])] -> do
    (n, p, many, e') <- described x
    (slot, e'') <- hurt e' y
    -- "one or more creatures deal damage to a player": once for each player
    let whole_ = L (["dealt-damage", ":source", L [n, p]] ++ slot ++ more)
    if many then return [T (L (["one-or-more", whole_] ++ [":each-player" | A ":to-player" : _ <- [slot], not (y == you_)])) True [] e''] else one e'' (unL whole_) False []
  -- damage from several sources at once is one time (603.2c), unless each of the damaged is meant
  App "isDealtDamage" [x] -> do { (n, p, _, e') <- described x; one e' ["dealt-damage", ":to-object", L [n, p]] (n == "_") [] }
  _ -> no "event" t
  where
    single r = r == Range (Num 1) (Just (Num 1))
    unL x = case x of { L xs -> xs; _ -> [x] }
    subjects x = case x of { App _ ys -> [(v, s) | s@(Some v _ _) <- ys] ++ concatMap subjects ys; _ -> [] }
    again ss x = case x of { Ref v | Just s <- lookup v ss -> s; App f ys -> App f (map (again ss) ys); _ -> x }
    one e' xs many os = return [T (L (if many then ["one-or-more", L xs] else xs)) many os e']
    subject x f more = do { (n, p, many, e') <- described x; one e' ([f, n] ++ [p | p /= "any"] ++ more) many [] }
    -- who defends is asked of the creature that attacks
    attacking x more = do
      (n, p, many, e') <- described x
      let n' = if n == "_" && x /= App "this" [] && not many then "attacker" else n
      one e' {attacker = if n' == "_" then Nothing else Just n'} (["attacks", n'] ++ [p | p /= "any"] ++ more) many []
    provided c x = do
      q <- c (env_ x)
      case pattern_ x of
        L [A "one-or-more", L xs] -> return x {pattern_ = L ["one-or-more", L (xs ++ [":when", q])]}
        L xs | ":when" `notElem` xs -> return x {pattern_ = L (xs ++ [":when", q])}
        _ -> Left "two conditions of an event"
    -- a permanent that has died is moved as the card it became
    leaving x f more = do
      (n, p, many, e') <- described x
      let new = L ["new-object", n]
      case x of
        App "this" [] -> one e' {goneThis = Just (L ["new-object", "gone"])} ([A f, "gone", p] ++ more) many []
        Some v _ _ -> one e' {gone = M.insert v new (gone e')} ([A f, n] ++ [p | p /= "any"] ++ more) many []
        Ref v -> one e' {gone = M.insert v (L ["new-object", "gone"]) (gone e')} ([A f, "gone", p] ++ more) many []
        App "host" _ -> one e' {goneHost = Just (L ["new-object", "gone"])} ([A f, "gone", p] ++ more) many []
        _ -> one e' ([A f, n, p] ++ more) many []
    described x = case x of
      App "this" [] -> return ("_" :: Sx, L ["is", "this"], False, e)
      App "host" _ -> return ("_", L ["is", L ["enchanted"]], False, e)
      As v y | not (used e v) -> described y
      Ref v -> return ("_", L ["is", ref e v], False, e)
      Some v r k | playerish k -> no "subject" x
                 | single r || r == Range (Num 1) Nothing -> do
        (cs, e') <- inner v (conjuncts k)
        p <- preds e' cs
        let many = not (single r)
        when (many && used e v) (Left "name for one or more")
        return (if used e' v || name e' v /= "_" then A (name e v) else "_", p, many, e')
      _ -> no "subject" x
    -- "an opponent" who controls it is named by what they control
    inner v cs = foldM step_ ([], e) cs
      where
        step_ (acc, e') c = case c of
          App f [Some w r k] | f `elem` ["controlledBy", "ownedBy", "castBy"], used e w ->
            if used e v then return (acc ++ [App f [Some [-1] r k]], put w (L [if f == "ownedBy" then "owner-of" else "controller-of", A (name e v)]) e') else Left "controller of something unnamed"
          _ -> return (acc ++ [c], e')
    who p = case p of
      Some v _ k | used e v -> do { q <- players e k; return ([A (name e v), q], e) }
      _ -> do { q <- players e p; return ([q], e) }
    by p = case p of
      Some v _ k | used e v -> do { q <- players e k; return ([":by", q, ":caster", A (name e v)], e) }
                 | App "player" [] <- k -> return ([], e)
      _ -> do { q <- players e p; return ([":by", q], e) }
    owner p v = case p of
      Some w _ k | used e w -> do { q <- players e k; return (q, put w (L ["owner-of", A (named v p)]) e) }
      _ -> do { q <- players e p; return (q, e) }
    named v p = case p of { Some w _ _ | used e w, not (used e v) -> "card"; _ -> name e v }
    nth n = case n of { App "second" [] -> return "2"; App "first" [] -> return "1"; App "third" [] -> return "3"; _ -> no "ordinal" n }
    hurt e' y = case y of
      Some v _ k | playerish k -> do { q <- players e' k; return ([":to-player", L [A (name e v), q]], e') }
                 | App "or" _ <- k -> no "damaged" k
                 | otherwise -> do { p <- preds e' (conjuncts k); return ([":to-object", L [A (name e v), p]], e') }
      App "you" [] -> return ([":to-player", L ["_", "you"]], e')
      _ -> do { x <- object e' y; return ([":to-object", L ["_", L ["is", x]]], e') }
    whose w = case w of
      App "your" [] -> return ([":of", "you"], e)
      App f [] | f `elem` ["each", "the", "theNext"] -> return ([], e)
      App "yourNext" [] -> return ([":of", "you"], e)
      Every v (App "player" []) -> return ([], put v (L ["active-player"]) e)
      Every v (App "opponent" []) -> return ([":of", L ["opponents"]], put v (L ["active-player"]) e)
      _ -> no "whose step" w

step :: Term -> C Sx
step s = case s of
  App "upkeep" [] -> return "upkeep"
  App "endStep" [] -> return "end"
  App "combat" [] -> return "beginning-of-combat"
  App "firstMain" [] -> return "precombat-main"
  App "secondMain" [] -> return "postcombat-main"
  App "drawStep" [] -> return "draw"
  _ -> no "step" s
