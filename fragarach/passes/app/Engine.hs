{-# LANGUAGE OverloadedStrings #-}
-- | Programs of the core language written in the engine's card language (S-expressions). One case per construct.
-- What has no case is refused with its name: nothing is approximated.
module Engine (Header (..), headers, convert, render) where

import Control.Monad (foldM, unless, when)
import Data.Char (isDigit, isUpper, toLower)
import Data.List (intercalate, isPrefixOf, isSuffixOf, partition, sortOn)
import qualified Data.Map.Strict as M
import Data.Maybe (fromMaybe, isJust)
import Data.String (IsString (..))
import Core

-- | What is printed on the card besides its text.
data Header = Header { named_, manaCost, superTypes, cardTypes, subTypes, power_, toughness_, loyalty_, indicator :: String }

-- | A file of them: card, layout, and one face on each line.
headers :: String -> M.Map String (String, [Header])
headers = M.fromListWith (\(l, b) (_, a) -> (l, a ++ b)) . map (header . fields) . lines
  where
    header l = case l of
      [oid, lay, n, c, sup, ty, sub_, p, t, loy, ind] -> (oid, (lay, [Header n c sup ty sub_ p t loy ind]))
      _ -> error ("not a header: " ++ take 80 (unwords l))
    fields s = case break (== '\t') s of { (a, _ : b) -> a : fields b; (a, []) -> [a] }

data Sx = A String | L [Sx] deriving (Eq, Show)

instance IsString Sx where fromString = A

render :: Sx -> String
render = intercalate "\n" . go
  where
    go x | length (flat x) <= 100 = [flat x]
    go (A s) = [s]
    go (L (h : xs)) = let (hd, rest) = span isAtom xs in case rest of
      [] -> ["(" ++ unwords (map flat (h : hd)) ++ ")"]
      _ -> close (("(" ++ unwords (map flat (h : hd))) : map ("  " ++) (concatMap go rest))
    go (L []) = ["()"]
    isAtom (A _) = True
    isAtom _ = False
    close ls = init ls ++ [last ls ++ ")"]
    flat (A s) = s
    flat (L xs) = "(" ++ unwords (map flat xs) ++ ")"

-- | A refusal says what has no counterpart.
type C = Either String

no :: String -> Term -> C a
no what t = Left (what ++ " " ++ headOf t)

headOf :: Term -> String
headOf t = case t of
  App f _ | take 1 f == "{" -> "mana"
          | isUpper (head (f ++ "a")) -> "Name"
          | otherwise -> f
  Num _ -> "number"
  Ref _ -> "reference"
  Some _ _ k -> "some " ++ headOf k
  Every _ k -> "every " ++ headOf k
  As _ k -> headOf k
  Ability _ -> "ability"

data E = E
  { names :: Names          -- what is referred to at all
  , sub :: M.Map Var Sx     -- names that stand for something other than a binding
  , amounts :: [Var]        -- bindings that are numbers
  , gone :: M.Map Var Sx    -- bindings that have changed zones since they were named
  , goneThis, goneHost :: Maybe Sx
  , zones :: M.Map Var Sx   -- where the cards of a binding are
  , taken :: M.Map Var [Sx] -- what was chosen from among them
  , ex :: Maybe Sx          -- x
  , searching :: Bool
  , done_ :: M.Map Var Sx   -- whether something was done
  , entering_ :: Bool
  , title_ :: String
  , printed :: (String, String)
  , sets :: [Var]           -- bindings that may hold any number of objects
  , whole :: M.Map Var Sx   -- the cards revealed until one was found
  , attacker :: Maybe Sx    -- what attacks, if not this
  , only_ :: Maybe Sx       -- what the mana may be spent on
  , linked :: Maybe [Var]   -- what this card exiles is remembered; by which names
  , anyTarget :: [Var]
  , together :: Bool        -- players choose at the same time
  , resolving :: Bool       -- in what an ability does, not in what is always true
  , delayed_ :: Bool }      -- in what is done later

used :: E -> Var -> Bool
used e v = M.member v (names e)

name :: E -> Var -> String
name e v = maybe "_" (('v' :) . drop 1) (M.lookup v (names e))

ref :: E -> Var -> Sx
ref e v = fromMaybe (A (name e v)) (M.lookup v (sub e))

put :: Var -> Sx -> E -> E
put v s e = e {sub = M.insert v s (sub e)}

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

-- Costs --------------------------------------------------------------------------------------------------------

mana :: Term -> C Sx
mana t = case t of
  App s [] | take 1 s == "{" -> return (A (map (\c -> if c == '_' then '/' else c) s))
  _ -> no "mana" t

-- | The parts of a cost, with the zone it is paid from where that is not the battlefield.
cost :: E -> [Stmt] -> C ([Sx], Maybe Sx, E)
cost e ss = case ss of
  [] -> return ([], Nothing, e)
  Choose v p r k : Act w q (App f [Ref u]) : rest | v == u, p == App "you" [], q == p, not (used e w), Just part <- lookup f [("sacrifice", "sacrifice"), ("discard", "discard"), ("tap", "tap-untapped")] -> do
    n <- exactly r
    c <- set e (App "and" [x | x <- conjuncts k, not (f == "tap" && x == atom "untapped")])
    paid v n (L ([part, A (name e v), c] ++ n)) rest
  -- what was paid with is called after the doing or after the choice
  Choose v p r k : Act w q (App "move" [Ref u, to]) : rest | v == u, p == App "you" [], q == p -> do
    n <- exactly r
    c <- set e k
    part <- case (to, c) of
      (App "handOf" _, L (A "permanents" : _)) -> return "return-to-hand"
      (App "exile" [], L (A "cards-in" : _)) -> return "exile-from"
      (App "exile" [], L (A "permanents" : _)) -> return "exile-from"
      _ -> no "cost of moving" to
    let nm = if used e v then name e v else name e w
        bound_ = put w (A nm) (put v (A nm) e)
    (ys, z, e') <- cost bound_ {sets = [x | x <- [v, w], not (null n)] ++ sets e} rest
    return (L ([part, A nm, c] ++ n) : ys, z, e')
  Act _ (App "you" []) t : rest -> case t of
    App "payMana" [m] -> do { x <- mana m; more [x] Nothing rest }
    App "tapSelf" [] -> more ["(tap)"] Nothing rest
    App "sacrifice" [App "this" []] -> more [L ["sacrifice", "_", L ["permanents", L ["is", "this"]]]] Nothing rest
    App "discard" [App "this" []] -> more [L ["discard", "_", L ["cards-in", "you", "hand", L ["is", "this"]]]] (Just "hand") rest
    App "move" [App "this" [], App "exile" []] -> more [L ["exile-from", "_", L ["permanents", L ["is", "this"]]]] Nothing rest
    App "move" [App "this" [], App "exile" [], App "from" [App "graveyardOf" [App "you" []]]] -> more [L ["exile-from", "_", L ["cards-in", "you", "graveyard", L ["is", "this"]]]] (Just "graveyard") rest
    App "move" [App "this" [], App "exile" [], App "from" [App "handOf" [App "you" []]]] -> more [L ["exile-from", "_", L ["cards-in", "you", "hand", L ["is", "this"]]]] (Just "hand") rest
    App "move" [App "this" [], App "handOf" _] -> more [L ["return-to-hand", "_", L ["permanents", L ["is", "this"]]]] Nothing rest
    App "payLife" [n] -> do { x <- number e n; more [L ["pay-life", x]] Nothing rest }
    App "payEnergy" [n] -> do { x <- energy n; more [L ["pay-energy", x]] Nothing rest }
    App "payEnergyN" [n] -> do { x <- number e n; more [L ["pay-energy", x]] Nothing rest }
    App "mill" [n] -> do { x <- number e n; more [L ["mill", x]] Nothing rest }
    App "remove" [Some _ r (App "counters" [k]), App "this" []] | Range a (Just b) <- r, a == b -> do { c <- counter k; n <- number e a; more [L ["remove-counters", c, n]] Nothing rest }
    _ -> no "cost" t
  s : _ -> Left ("cost " ++ kindOf s)
  where
    more xs z rest = do { (ys, z', e') <- cost e rest; return (xs ++ ys, if isJust z then z else z', e') }
    paid v n part rest = do { (ys, z, e') <- cost e {sets = [v | not (null n)] ++ sets e} rest; return (part : ys, z, e') }

exactly :: Range -> C [Sx]
exactly r = case r of
  Range (Num 1) (Just (Num 1)) -> return []
  Range (Num a) (Just (Num b)) | a == b -> return [":count", A (show a)]
  _ -> Left "cost of a variable number"

energy :: Term -> C Sx
energy t = A . show <$> go t
  where go x = case x of { App "oneEnergy" [] -> return (1 :: Int); App "moreEnergy" [y] -> (+ 1) <$> go y; _ -> no "energy" x }

-- | The cost of a keyword, said as a phrase.
phrase :: E -> Term -> C [Sx]
phrase e t = case t of
  App "and" xs -> concat <$> mapM (phrase e) xs
  App s [] | take 1 s == "{" -> (: []) <$> mana t
  App "payLife" [n] -> (\x -> [L ["pay-life", x]]) <$> number e n
  App "discard" [Some _ r k] -> do { n <- exactly r; p <- cardPreds e (conjuncts k); return [L (["discard", "_", L (["cards-in", "you", "hand"] ++ [p | p /= "any"])] ++ n)] }
  App "sacrifice" [Some _ r k] -> do { n <- exactly r; p <- preds e (conjuncts k); return [L (["sacrifice", "_", L ["permanents", conj [p, L ["controlled-by", "you"]]]] ++ n)] }
  App "move" [Some _ r k, App "exile" []] | App "inZone" [App "graveyardOf" [App "you" []]] `elem` conjuncts k -> do { n <- exactly r; s <- set e {title_ = ""} (notThis k); return [L (["exile-from", "_", s] ++ n)] }
  _ -> no "keyword cost" t
  where notThis k = App "and" [if c == App "otherThan" [App "this" []] then App "not" [App "this" []] else c | c <- conjuncts k]

-- | A Clue token (111.10f), written out for when `create-clues` cannot say whose it is.
clue :: Sx
clue = L ["token", quote "Clue", L ["types", "artifact"], L ["subtypes", "clue"],
          L ["activated", L ["cost", "{2}", L ["sacrifice", "_", L ["permanents", L ["is", "this"]]]], L ["draw", "you", "1"]]]

-- Keywords -----------------------------------------------------------------------------------------------------

-- | A keyword as it stands on the card, or as what it is an abbreviation for.
keyword :: E -> Term -> C Sx
keyword e t = case t of
  App "enchant" [k] -> (\p -> L ["enchant", p]) <$> preds e (conjuncts k)
  App "enchantPlayer" [] -> return (L ["enchant", "player"])
  App "chooseBackground" [] -> kw "choose-a-background" []
  App "Doctor_s_companion" [] -> kw "doctors-companion" []
  App f [] | isUpper (head f) -> no "keyword" t
           | otherwise -> kw f []
  App "kwCost" [App "equip" [], m] -> kw "equip" . pure =<< mana m   -- the keyword, so that "equip abilities" find it (702.6a)
  App "kwCost" [App "bestow" [], m] -> (\c -> L ["bestow", L ["cost", c]]) <$> mana m
  App "kwCost" [App "basic_landcycling" [], m] -> (\c -> L ["keyword", "typecycling", L ["and", "land", L ["supertype", "basic"]], c]) <$> mana m
  App "kwCost" [App "landcycling" [], m] -> (\c -> L ["keyword", "typecycling", "land", c]) <$> mana m
  App "kwCost" [App f [], m] | "cycling" `isSuffixOf` f, f /= "cycling" -> (\c -> L ["keyword", "typecycling", L ["subtype", A (take (length f - 7) f)], c]) <$> mana m
                             | f `elem` costly -> (\c -> L ["keyword", lower f, L ["cost", c]]) <$> mana m
                             | otherwise -> (\c -> L ["keyword", lower f, c]) <$> mana m
  App "kwNum" [App "devour" [], n] -> number e n >>= \x -> kw "devour" ["creature", x]
  App "kwNum" [App f [], n] -> number e n >>= \x -> kw f [x]
  App "kwNumCost" [App "suspend" [], n, m] -> (\x c -> L ["keyword", "suspend", x, L ["cost", c]]) <$> number e n <*> mana m
  App "kwNumCost" [App f [], n, m] -> (\x c -> L ["keyword", lower f, x, c]) <$> number e n <*> mana m
  App "kwDash" [App f [], c] | f `elem` costly -> (\x -> L ["keyword", lower f, L ("cost" : x)]) <$> phrase e c
  App "affinityFor" [k] -> preds e (conjuncts k) >>= \p -> kw "affinity" [p]
  App "hexproofFrom" [c] -> pred1 e c >>= \p -> kw "hexproof-from" [p]
  App "prototype" [m, App "size" [Num a, Num b]] -> (\c -> L ["prototype", c, A (show a), A (show b)]) <$> mana m
  _ | "protection" `isPrefixOf` headOf t -> (\ms -> L ["static", L ("affect" : "this" : ms)]) <$> protection e t
  _ -> no "keyword" t
  where
    kw f xs = return (L ("keyword" : lower f : xs))
    costly = ["blitz", "buyback", "disguise", "echo", "entwine", "escape", "foretell", "madness", "megamorph", "miracle", "morph", "plot", "squad", "ward", "warp"]

protection :: E -> Term -> C [Sx]
protection e t = case t of
  App "protectionFrom" [c] -> (\p -> [L ["protection", p]]) <$> pred1 e c
  App "protectionFromKind" [k] -> (\p -> [L ["protection", p]]) <$> preds e (conjuncts k)
  App "protectionFromBoth" [a, b] -> (\p q -> [L ["protection", p], L ["protection", q]]) <$> pred1 e a <*> pred1 e b
  _ -> no "keyword" t

-- | Several keywords said together, or one ability.
granted :: E -> Term -> C [Sx]
granted e t = case t of
  App "and" ks -> concat <$> mapM (granted e) ks
  Ability a -> map (\x -> L ["add-ability", x]) <$> ability_ e a
  _ | "protection" `isPrefixOf` headOf t -> protection e t
    | otherwise -> (\k -> [L ["add-ability", k]]) <$> keyword e t

-- Lasting changes ----------------------------------------------------------------------------------------------

-- | The rules that a change makes for the objects it is about.
changes :: E -> Term -> [Term] -> C [Sx]
changes e o cs
  | [App "gainControl" [x]] <- cs = do { p <- players e o; y <- object e x; return [L ["affect", y, L ["control", p]]] }
  | [App "may" [App f [x]]] <- cs, o == you_, f `elem` ["play", "cast"] = do
      y <- object e x
      z <- case x of { Ref v -> maybe (Left "permission for an unknown zone") return (M.lookup v (zones e)); _ -> no "permission" x }
      return [L ["affect", y, if f == "play" then L ["may-play"] else L ["may-cast", ":from", z]]]
  | App "both" [a, b] <- o = (++) <$> changes e a cs <*> changes e b cs
  | otherwise = do
      let (rules, mods) = partition isRule cs
      rs <- mapM rule_ rules
      ms <- concat <$> mapM modification mods
      x <- if null ms then return "this" else about
      return ([L ("affect" : x : ms) | not (null ms)] ++ rs)
  where
    about = object e o
    isRule c = headOf c `elem` ["staysTapped", "doesntUntap", "costsLess", "costsMore", "costsLessForEach"]
    rule_ c = case c of
      App f [] | f `elem` ["staysTapped", "doesntUntap"] -> do { p <- match; return (L ["forbid", L ["untaps", "_", p, ":untap-step"]]) }
      App "costsLess" [m] -> do { p <- spells; n <- generic m; return (L ["cost-reduction", p, n]) }
      App "costsMore" [m] -> do { p <- spells; n <- generic m; return (L ["cost-increase", p, n]) }
      App "costsLessForEach" [m, k] -> do { p <- spells; n <- generic m; s <- set e k; return (L ["cost-reduction", p, if n == "1" then L ["count", s] else L ["*", n, L ["count", s]]]) }
      _ -> no "rule" c
    match = case o of
      Every v k | not (used e v) -> preds e (conjuncts k)
      _ -> (\x -> L ["is", x]) <$> about
    spells = case o of
      App "this" [] -> return (L ["is", "this"])
      Every v k | not (used e v), atom "spell" `elem` conjuncts k -> (\p -> conj ["spell", p]) <$> preds e (conjuncts k)
      _ -> no "cheaper" o
    generic m = case m of
      App ('{' : s) [] | (d, "}") <- span (/= '}') s, all isDigit d -> return (A d)
                       | s == "X}" -> number e (atom "x")
      _ -> Left "change of a colored cost"
    modification c = case c of
      App "gets" [App "change" [a, b]] -> (\x y -> [L ["modify-pt", x, y]]) <$> number e a <*> number e b
      App "getsForEach" [App "change" [a, b], k] -> do { s <- per k; x <- scaled a s; y <- scaled b s; return [L ["modify-pt", x, y]] }
      Ability _ -> granted e c
      App "cannot" [App "gainAnyLife" []] -> return ["(cant-gain-life)"]
      App "cannot" [App "castMoreThan" [Num n, App "spell" []]] -> return [L ["cant-cast", "any", ":more-than", A (show n)]]
      App "cannot" [App "cast" [Every v k]] | not (used e v) -> (\p -> [L ["cant-cast", p]]) <$> cardPreds e [x | x <- conjuncts k, x /= atom "spell"]
      App "becomes" [App "size" [a, b], k] -> modification (App "becomesWith" [App "size" [a, b], k])
      App "losesAllAbilities" [] -> return ["(lose-all-abilities)"]
      App "has" ks -> concat <$> mapM (granted e) ks
      App "loses" [App f []] -> return [L ["lose-ability", lower f]]
      App "cantBlock" [] -> return ["(cant-block)"]
      App "cantAttack" [] -> return ["(cant-attack)"]
      App "cantAttackOrBlock" [] -> return ["(cant-attack)", "(cant-block)"]
      App "cantBeBlocked" [] -> return ["(unblockable)"]
      App "cantBeBlockedBy" [k] -> (\p -> [L ["block-restriction", L ["not", p]]]) <$> preds e (blockers k)
      App "blocksOnly" [k] -> (\p -> [L ["can-block-only", p]]) <$> preds e (blockers k)
      App "attacksIfAble" [] -> return ["(must-attack)"]
      App "cantBeCountered" [] -> return ["(cant-be-countered)"]
      App "basePT" [App "size" [a, b]] -> (\x y -> [L ["set-base-pt", x, y]]) <$> number e a <*> number e b
      App "pTEqual" [n] -> (\x -> [L ["cda-pt", x, x]]) <$> number e n
      App "becomesWith" (App "size" [a, b] : k : ks) -> do
        x <- number e a
        y <- number e b
        as <- becoming (conjuncts k)
        gs <- concat <$> mapM (granted e) ks
        return (as ++ [L ["set-base-pt", x, y]] ++ gs)
      _ -> no "change" c
    -- only creatures block
    blockers k = case filter (/= atom "Creature") (conjuncts k) of { [] -> conjuncts k; cs' -> cs' }
    per k = case conjuncts k of
      App "counters" [c] : [App "onObject" [x]] -> (\y z -> L ["counters", y, z]) <$> object e x <*> counter c
      _ -> (\s -> L ["count", s]) <$> set e k
    scaled a s = case a of
      Num 0 -> return "0"
      Num 1 -> return s
      Num n -> return (L ["*", A (show n), s])
      _ -> no "scale" a
    becoming ws = do
      let names_ = [w | App w [] <- ws]
          ts = [w | w <- names_, w `elem` typeWords]
          cs' = [w | w <- names_, w `elem` colorWords]
          ss = [w | w <- names_, isUpper (head w), w `notElem` typeWords, w `notElem` superWords]
      unless (length names_ == length ws && length ts + length cs' + length ss == length ws) (Left "change into a description")
      -- "becomes a Golem artifact creature": what it was it stays, but for its creature types (205.1a, 205.1b)
      return ([L ("add-types" : map lower ts) | not (null ts)] ++ [L ("set-subtypes" : map lower ss) | not (null ss)] ++ [L ("set-colors" : map A cs') | not (null cs')])

duration :: E -> Term -> C Sx
duration e w = case w of
  App f [] | f `elem` ["thisTurn", "thisTurnSpan"] -> return ":end-of-turn"
           | f `elem` ["noEnd", "always"] -> return ":forever"
           | f == "untilYourNextTurn" -> return ":until-your-next-turn"
  App "forAsLongAs" [App "controls" [App "you" [], App "this" []]] -> return (L [":while", L ["holds", "this", L ["controlled-by", "you"]]])
  App "forAsLongAs" [c] -> (\x -> L [":while", x]) <$> condition e c
  _ -> no "duration" w

-- Statements ---------------------------------------------------------------------------------------------------

kindOf :: Stmt -> String
kindOf s = case s of
  Act _ _ t -> headOf t
  Fact _ t -> headOf t
  Choose {} -> "choose"
  May {} -> "may"
  If {} -> "if"
  EachPlayer {} -> "each player"
  Times {} -> "repeat"
  Lasting _ _ _ cs -> unwords (map headOf cs)
  Later _ t _ _ -> "later " ++ headOf t
  Replace _ t _ -> "replace " ++ headOf t
  Let _ -> "let"
  Block {} -> "block"

you_ :: Term
you_ = App "you" []

block :: E -> [Stmt] -> C [Sx]
block e ss = fst <$> run e ss

run :: E -> [Stmt] -> C ([Sx], E)
run e ss = case ss of
  [] -> return ([], e)
  -- "you may put a land card onto the battlefield": whoever chooses none does nothing
  May v p (Choose w q r k : b) : rest | p == q, Just r' <- orNone r, not (null b), all ((w `elem`) . stmtUses) b, isRight (set e k), not (used e v && isRight (paying p (Choose w q r k : b))) -> do
    (x, e') <- run e (Choose w q r' k : b)
    (y, e'') <- run e' {done_ = M.insert v (L ["exists", ref e w]) (done_ e')} rest
    return (x ++ y, e'')
  -- "unless they pay", "if you do": a cost paid now
  May v p b : If _ (App "not" [App "done" [Ref u]]) c [] : rest | u == v, Right x <- paying p b, not (later v rest) -> do
    c' <- block e c
    who <- players e p
    (xs, e') <- run e rest
    return (L (["unless-pays", who, L ("cost" : x)] ++ c') : xs, e')
  May v p b : rest | used e v, Right x <- paying p b -> do
    who <- players e p
    (xs, e') <- run e {done_ = M.insert v (ref e v) (done_ e)} rest
    return (L ["as", A (name e v), L ["pay", L ("cost" : x), ":by", who, ":optional"]] : xs, e')
  -- what is done with the result of something optional is as optional
  May v p b : rest | ds <- concatMap stmtDefs b, uses <- any (`elem` ds) . stmtUses, (inside, after) <- span uses rest, not (null inside), not (any uses after) -> do
    (x, e') <- stmt_ e (May v p (b ++ inside))
    (y, e'') <- run e' after
    return (x ++ y, e'')
  -- something shuffled into its owner's library: that library is shuffled, whoever does it
  s@(Act _ p (App "move" (x : App "libraryOf" [App "ownerOf" [y]] : _))) : Act w q (App "shuffle" []) : rest | x == y, p == q, not (manifold e x), not (used e w) -> do
    o <- players e (App "ownerOf" [x])
    (a, e') <- stmt_ e s
    (b, e'') <- run e' rest
    return (a ++ [L ["shuffle", o]] ++ b, e'')
  s : rest -> do
    (x, e') <- stmt_ e s
    (y, e'') <- run e' rest
    return (x ++ y, e'')
  where
    paying p b = do
      (xs, z, _) <- cost e (map (mine p) b)
      -- a card that has left the battlefield can't be paid with there
      if (isJust z && z /= Just "graveyard") || null xs || (p /= you_ && any (not . plain) xs) || (isJust (goneThis e) && any ofThis xs) then Left "not a cost" else return xs
    ofThis x = case x of { L [_, _, L [A "permanents", L [A "is", A "this"]]] -> True; _ -> False }
    isRight = either (const False) (const True)
    orNone r = case r of { Range (Num 1) (Just b) -> Just (Range (Num 0) (Just b)); Range (Num 0) _ -> Just r; _ -> Nothing }
    plain x = case x of { A _ -> True; L (A f : _) -> f `elem` ["pay-life", "pay-energy"]; _ -> False }
    mine p s = case s of { Act v q t | q == p -> Act v you_ t; _ -> s }
    later v rest = v `elem` concatMap stmtUses rest

stmt_ :: E -> Stmt -> C ([Sx], E)
stmt_ e s = case s of
  Act v p t -> case p of
    Every w k | alone k -> do { q <- players e k; act (put w q e) v q t }
              | not (used e w), not (used e v) -> do { q <- players e k; x <- fst <$> act (put w "q" e) v "q" t; return ([L ["together", L (["for-each", "q", q] ++ x)]], e) }
    _ -> do { q <- players e p; act e v q t }
  Fact v t -> act e v "you" t
  Choose v (App "chance" []) r k -> do
    n <- exactly r
    c <- set e k
    return ([L (["choose-random", nm v, c] ++ n)], e {sets = v : sets e, zones = maybe id (M.insert v) (zoneOfKind k) (zones e)})
  Choose v p r k
    | searching e, App "inZone" [App "libraryOf" [o]] : _ <- [z | z@(App "inZone" _) <- conjuncts k] -> do
        q <- players e p
        unless (o == p) (Left "search of another library")
        n <- case r of { Range a (Just b) | a == b || a == Num 0 -> number e b; _ -> Left "search for any number" }
        c <- cardPreds e [x | x <- conjuncts k, x /= App "inZone" [App "libraryOf" [o]]]
        return ([if c == "any" then L ["search-any", nm v, q, n] else L ["search", nm v, q, "library", c, n]], e {zones = M.insert v "library" (zones e), sets = v : sets e})
    | [App "inZone" [App "libraryOf" _]] <- [z | z@(App "inZone" [App "libraryOf" _]) <- conjuncts k] -> Left "choose from a library"
    | otherwise -> do
        q <- players e p
        c <- set e k
        n <- case r of
          Range (Num 1) (Just (Num 1)) -> return []
          Range a (Just b) | a == b -> (\x -> [":count", x]) <$> number e a
          Range (Num 0) (Just b) -> (\x -> [":up-to", x]) <$> number e b
          Range (Num 0) Nothing -> return [":up-to", L ["count", c]]
          _ -> Left "range of a choice"
        let from = [w | App f [Ref w] <- inner (conjuncts k), f == "among"]
            inner xs = concat [case x of { App "inZone" [y] -> [y]; _ -> [x] } | x <- xs]
            z = case from of { w : _ -> M.lookup w (zones e); _ -> zoneOfKind k }
            hidden = [":hidden" | together e, L (A "cards-in" : _ : A "hand" : _) <- [c]]
        return ([L (["choose", nm v, c, ":by", q] ++ n ++ hidden)], e { zones = maybe id (M.insert v) z (zones e), sets = [v | not (null n)] ++ sets e, taken = foldr (\w -> M.insertWith (++) w [ref e v]) (taken e) from })
  May v p b -> do
    q <- players e p
    x <- block e b
    let m = L (["may", ":by", q] ++ x)
    return (if used e v then ([L ["as", nm v, m]], e {done_ = M.insert v (nm v) (done_ e)}) else ([m], e))
  If v c a b -> do
    unless (not (used e v)) (Left "name of a branch")
    q <- condition e c
    x <- block e a
    y <- block e b
    return ([L (["if", q] ++ x ++ (if null y then [] else ":else" : y))], e)
  EachPlayer v p b
    | alone p -> do { q <- players e p; run (put v q e) b }
    | Just ps <- eachAlone p -> do { xs <- mapM (\q -> players e q >>= \y -> block (put v y e) {together = True} b) ps; return ([L ("together" : concat xs)], e) }
    | otherwise -> do
        q <- object e (Every [-1] p)
        x <- block e {together = True} b
        return ([L ["together", L (["for-each", nm v, q] ++ x)]], e)
  Times n b -> do { m <- number e n; x <- block e b; return ([L (["for-each", "_", m] ++ x)], e) }
  Let t -> do
    n <- number e t
    let k = if ex e == Just "n" then "m" else "n"
    return ([L ["let", k, n]], e {ex = Just k})
  Lasting v _ o [App "staysTappedNext" []] | not (used e v), not (manifold e o) -> do
    x <- object e o
    return ([L ["effect", L [":through-next-untap-of", L ["controller-of", x]], L ["forbid", L ["untaps", "_", L ["is", x], ":untap-step"]]]], e)
  Lasting v w o cs -> do
    unless (not (used e v)) (Left "name of an effect")
    d <- duration e w
    rs <- changes e o cs
    return ([L ("effect" : d : rs)], e)
  Later v (App "done" [Ref u]) ts b | Just d <- M.lookup u (done_ e), not (used e v) -> do
    t <- mapM (target_ e) ts
    x <- block (chosen ts e) b
    return ([L ["if", d, L ("reflexive" : t ++ x)]], e)
  Later v t ts b | not (used e v) -> do
    (ev, life) <- case t of
      App "eachTimeThisTurn" [x] -> return (x, [":this-turn"])
      App "nextTime" [App "thisTurn" [x]] -> return (x, [":once", ":this-turn"])
      App "thisTurn" [x] -> return (x, [":once", ":this-turn"])
      App "atBeginning" [App "stepOf" [App f [], _]] | f `elem` ["theNext", "yourNext"] -> return (t, [":once"])
      App "endOfCombat" [] -> return (t, [":once"])
      _ -> no "later" t
    es <- event e ev
    case es of
      [T p _ [] e'] -> do { g <- mapM (target_ e') ts; x <- block (chosen ts e') {delayed_ = True} b; return ([L (["delayed", p] ++ life ++ g ++ x)], e) }
      _ -> Left "later, one of several"
  Block v b | not (used e v) -> run e b
  -- "when you do", after something that was not a choice: it was done if there is a result
  Block v [Act w p t] | not (used e w) -> do { (x, e') <- stmt_ e (Act v p t); return (x, e' {done_ = M.insert v (L ["exists", ref e v]) (done_ e')}) }
  Block v [c@(Choose w _ _ _), a@(Act _ _ _)] -> do { (x, e') <- run e [c, a]; return (x, e' {done_ = M.insert v (L ["exists", ref e w]) (done_ e')}) }
  _ -> Left ("statement " ++ kindOf s)
  where
    nm v = A (name e v)

-- | A player who is one, not each of several.
alone :: Term -> Bool
alone p = case p of { App f _ -> f `elem` ["controllerOf", "ownerOf", "defendingPlayer", "activePlayer", "you"]; Ref _ -> True; As _ k -> alone k; _ -> False }

-- | "You and that player".
eachAlone :: Term -> Maybe [Term]
eachAlone p = case p of
  App f ps | f `elem` ["or", "both", "and"], all alone ps -> Just ps
  _ -> Nothing

zoneOfKind :: Term -> Maybe Sx
zoneOfKind k = case [z | App "inZone" [App z _] <- conjuncts k] of
  "graveyardOf" : _ -> Just "graveyard"
  "aGraveyard" : _ -> Just "graveyard"
  "handOf" : _ -> Just "hand"
  "exile" : _ -> Just "exile"
  _ -> Nothing

chosen :: [Target] -> E -> E
chosen ts e = e
  { zones = foldr (\(Target v _ k) -> maybe id (M.insert v) (zoneOfKind k)) (zones e) ts
  , sets = [v | Target v r _ <- ts, r /= Range (Num 1) (Just (Num 1))] ++ sets e
  , anyTarget = [v | Target v _ (App "or" k) <- ts, any playerish k] ++ anyTarget e }

target_ :: E -> Target -> C Sx
target_ e (Target v r k) = do
  c <- set e k
  n <- case r of
    Range (Num 1) (Just (Num 1)) -> return []
    Range a (Just b) | a == b -> (\x -> [":count", x]) <$> number e a
    Range (Num 0) (Just b) -> (\x -> [":up-to", x]) <$> number e b
    Range a (Just b) -> (\x y -> [":up-to", y, ":min", x]) <$> number e a <*> number e b
    Range (Num 0) Nothing -> return [":any-number"]
    _ -> Left "range of targets"
  return (L (["target", A (name' v), c] ++ n))
  where name' w = if used e w then name e w else "t"

-- | What a player does, or what happens. The results that can be named are objects and amounts.
act :: E -> Var -> Sx -> Term -> C ([Sx], E)
act e v p t = case t of
  App f (App "both" [a, b] : more) | f `elem` ["destroy", "sacrifice", "move", "tap", "untap", "discard"], not (used e v) -> do
    (x, _) <- act e v p (App f (a : more))
    (y, _) <- act e v p (App f (b : more))
    return ([L ("together" : map bareName (x ++ y))], e)
  -- "the next N damage … this turn": a shield used up the first time it applies (615.8), not one for the whole turn
  App "thisTurn" [App "preventNext" [n, x]] -> do { m <- number e n; preventingWhile (L [":next-time", ":this-turn"]) (hurting x) [":amount", m] }
  App "thisTurn" [App "preventCombatDamage" []] -> plain (L ["effect", ":end-of-turn", L ["prevent", L ["dealt-damage", ":combat"]]])
  App "thisTurn" [App "preventBy" [d, x]] | not (manifold e x) -> do
    y <- object e x
    c <- case d of { App "combatDamage" [] -> return [":combat"]; App "anyDamage" [] -> return []; _ -> no "damage" d }
    preventing (return [[":source", L ["_", L ["is", y]]] ++ c]) []
  App "gainControl" [x] -> object e x >>= \y -> plain (L ["effect", ":forever", L ["affect", y, L ["control", p]]])
  App "revealHand" [] -> plain (L ["reveal", L ["cards-in", p, "hand"]])
  App "revealUntil" [k] -> do
    c <- cardPreds e (conjuncts k)
    let seen = A (name e v ++ "all")
    unless (used e v) (Left "cards nobody uses")
    return ([L ["let", seen, L ["library-until", p, c]], L ["reveal", seen], L ["let", nm, L ["objects", "library", conj [L ["is", seen], c]]]]
      , e {zones = M.insert v "library" (zones e), sets = v : sets e, whole = M.insert v seen (whole e), taken = M.insert v [nm] (taken e)})
  -- `(investigate)` is always yours: another player's Clue is written out, under them (701.16a)
  App "act0" [App "investigate" []] | p /= "you" -> plain (L ["create-tokens", "1", clue, ":under", p])
  App "act0" [App f []] | Just x <- lookup f [("proliferate", L ["proliferate", p]), ("populate", "(populate)"), ("investigate", "(investigate)"), ("manifest_dread", "(manifest-dread)")] -> plain x
  App "act0" [x] -> no "keyword action" x
  App "actN" [App f [], n] | f `elem` ["discover", "adapt", "monstrosity", "bolster", "mobilize"], p == "you" -> number e n >>= \x -> plain (L [A f, x])
                           | f == "incubate" -> number e n >>= \x -> plain (L ["incubate", p, x])
  App "amass" [k, n] -> do { x <- number e n; w <- case k of { App s [] -> return (lower s); _ -> no "amass" k }; plain (L ["amass", p, w, x]) }
  App "createAttacking" (n : k : gs) -> making n k gs [":tapped", ":attacking"]
  App "draw" [n] -> do { x <- number e n; objects_ (L ["draw", p, x]) (Just "hand") }
  App "gainLife" [n] -> number e n >>= \x -> amount_ (L ["gain-life", p, x])
  App "loseLife" [n] -> number e n >>= \x -> amount_ (L ["lose-life", p, x])
  App "deal" [s, n, o] -> do { a <- object e s; x <- number e n; damage a x o }
  App "destroy" [x] -> moving e x >>= \y -> lost x (L ["destroy", y])
  App "destroy" [x, App "cantBeRegenerated" []] -> object e x >>= \y -> lost x (L ["destroy", y, ":no-regenerate"])
  -- later it may be another player's, who isn't told to sacrifice it (701.21a)
  App "sacrifice" [x] | delayed_ e, p == "you", not (used e v) -> object e x >>= \y -> lost x (L ["sacrifice", L ["permanents", conj [L ["is", y], L ["controlled-by", p]]]])
  App "sacrifice" [x] -> object e x >>= \y -> lost x (L ["sacrifice", y])
  App "discard" [x] -> object e x >>= \y -> objects_ (L ["discard", y]) (Just "graveyard")
  App "discardHand" [] -> objects_ (L ["discard", L ["cards-in", p, "hand"]]) (Just "graveyard")
  App "move" (x : to : _) -> move x to
  App "exileUntilLeaves" [x] -> moving e x >>= \y -> objects_ (L ["exile-until", y]) (Just "exile")
  App "putOn" [Some _ r (App "counters" [k]), x] | Range a (Just b) <- r, a == b -> do { c <- counter k; n <- number e a; y <- object e x; objects_ (L (["put-counters", y, c, n] ++ [z | p /= "you", z <- [":by", p]])) Nothing }
  App "remove" [Some _ r (App "counters" [k]), x] | Range a (Just b) <- r, a == b -> do { c <- counter k; n <- number e a; y <- object e x; plain (L ["remove-counters", y, c, n]) }
  App "getEnergy" [n] -> energy n >>= \x -> plain (L ["put-counters", p, "energy", x])
  App "addMana" [m] -> made m >>= \xs -> (if used e v then Left "name of mana" else return (xs, e))
  App "create" (n : k : gs) -> making n k gs []
  App "createCopy" [n, o] -> do { x <- number e n; y <- object e o; objects_ (L (["create-token-copy", y] ++ [z | x /= "1", z <- [":count", x]])) Nothing }
  App "shuffle" [] -> plain (L ["shuffle", p])
  App "searchLibrary" [] -> if used e v then Left "name of a search" else return ([], e {searching = True})
  App "reveal" [x] -> object e x >>= \y -> objects_ (L ["reveal", y]) (zoneOf x)
  App "tap" [x] -> object e x >>= \y -> objects_ (L ["tap", y]) Nothing
  App "untap" [x] -> object e x >>= \y -> objects_ (L ["untap", y]) Nothing
  App "counterSpell" [x] -> object e x >>= \y -> plain (L ["counter", y])
  App "regenerate" [x] -> object e x >>= \y -> plain (L ["regenerate", y])
  App "transform" [x] -> object e x >>= \y -> plain (L ["transform", y])
  App "attach" [a, b] | manifold e a, not (manifold e b) -> (\x y -> L ["for-each", "o", x, L ["attach", "o", y]]) <$> object e a <*> object e b >>= plain
  App "attach" [a, b] | manifold e b -> (\x y -> L ["for-each", "o", y, L ["attach", x, "o"]]) <$> object e a <*> object e b >>= plain
  App "attach" [a, b] -> (\x y -> L ["attach", x, y]) <$> object e a <*> object e b >>= plain
  App "fights" [a, b] | manifold e b, not (manifold e a) -> (\x y -> L ["for-each", "o", y, L ["fight", x, "o"]]) <$> object e a <*> object e b >>= plain
  App "fights" [a, b] -> (\x y -> L ["fight", x, y]) <$> object e a <*> object e b >>= plain
  App "actN" [App f [], n] | f `elem` ["scry", "surveil"] -> number e n >>= \x -> plain (L [A f, p, x])
  App "mill" [n] -> number e n >>= \x -> objects_ (L ["mill", p, x]) (Just "graveyard")
  App "investigate" [] | p == "you" -> plain "(investigate)"
  App "proliferate" [] -> plain (L ["proliferate", p])
  App "lookAtTop" [n, o] -> do { x <- number e n; q <- players e o; top [L ["look-at", p, nm]] q x }
  App "revealTop" [n, o] -> do { x <- number e n; q <- players e o; top [L ["reveal", nm]] q x }
  App "exileTop" [n, o] -> do { x <- number e n; q <- players e o; objects_ (L [exiling, L ["top-of-library", q, x]]) (Just "exile") }
  App "copy" [x] -> object e x >>= \y -> objects_ (L (["copy-spell", y] ++ [z | p /= "you", z <- [":by", p]])) Nothing
  App "newTargets" [x] -> object e x >>= \y -> plain (L ["choose-new-targets", y])
  App "entersTapped" [App "this" []] | entering_ e -> plain "(enter-tapped)"
  App "payLife" [n] -> number e n >>= \x -> plain (L ["pay", L ["cost", L ["pay-life", x]], ":by", p])
  _ -> no "action" t
  where
    nm = A (name e v)
    plain x | used e v = Left "name of a result"
            | otherwise = return ([x], e)
    objects_ x z | used e v = return ([L ["as", nm, x]], e {zones = maybe id (M.insert v) z (zones e), sets = v : sets e})
                 | otherwise = return ([x], e)
    bareName x = case x of { L [A "as", _, y] -> y; _ -> x }
    exiling = if isJust (linked e) then "exile-linked" else "exile" :: Sx
    -- After a move the name means what the object became (400.7). "Its power" still looks at what it was, so what
    -- died or was sacrificed keeps its old name for everything but another move.
    moved x s z = renamed x s z (\w n e' -> (put w n e') {gone = M.delete w (gone e')}) (\n e' -> (put [] n e') {goneThis = Nothing})
    lost x s = renamed x s "graveyard" (\w n e' -> e' {gone = M.insert w n (gone e')}) (\n e' -> e' {goneThis = Just n})
    renamed x s z one_ this_ = case x of
      _ | used e v -> (\(y, e') -> (y, follow nm e')) <$> objects_ s (Just z)
      Ref w -> let n = again w (A (name e w)) in return ([L ["as", n, s]], follow n e)
      App "this" [] -> let n = again [] "v0" in return ([L ["as", n, s]], follow n e)
      _ -> return ([s], e)
      where again w first_ = case (M.lookup w (sub e), first_) of
              (Just (A o), _) | take 1 o == "v" -> A (o ++ "new")
              (_, A o) -> A (o ++ "new")
              _ -> first_
            follow n e' = case x of
              Ref w -> let e'' = one_ w n e' in e'' {zones = M.insert w z (zones e''), sets = if M.lookup w (sub e'') == Just n then w : sets e'' else sets e''}
              App "this" [] -> this_ n e'
              _ -> e'
    hurting x = do
      y <- object e x
      return (case x of
        Ref w | w `elem` anyTarget e -> [[":to-object", L ["_", L ["is", y]]], [":to-player", L ["_", y]]]
        App "you" [] -> [[":to-player", L ["_", "you"]]]
        _ -> [[":to-object", L ["_", L ["is", y]]]])
    preventing = preventingWhile ":end-of-turn"
    preventingWhile d slots more = do { ss <- slots; plain (L (["effect", d] ++ [L (["prevent", L ("dealt-damage" : s)] ++ more) | s <- ss])) }
    making n k gs flags = do
      x <- number e n
      extra <- concat <$> mapM abilities gs
      y <- create x k extra flags
      objects_ y (Just "battlefield")
    amount_ x | used e v = return ([L ["as", nm, x]], e {amounts = v : amounts e})
              | otherwise = return ([x], e)
    zoneOf x = case x of { Ref w -> M.lookup w (zones e); _ -> Nothing }
    top more q x = do
      unless (used e v) (Left "cards nobody uses")
      return (L ["let", nm, L ["top-of-library", q, x]] : more, e {zones = M.insert v "library" (zones e), sets = v : sets e})
    -- damage to each of several is dealt at the same time
    damage a x o = case o of
      App "both" [c, d] | not (used e v) -> do { (y, _) <- damage a x c; (z, _) <- damage a x d; return ([L ("together" : concatMap bare (y ++ z))], e) }
      Every w k -> do { c <- set e k; let { q = A (if used e w then name e w else "o") }; if used e v then Left "amount of several" else return ([L ["together", L ["for-each", q, c, L ["damage", a, x, q]]]], e) }
      _ | manifold e o, not (used e v) -> object e o >>= \y -> return ([L ["together", L ["for-each", "o", y, L ["damage", a, x, "o"]]]], e)
      _ -> object e o >>= \y -> amount_ (L ["damage", a, x, y])
    bare x = case x of { L ("together" : ys) -> ys; _ -> [x] }
    move x to = case (x, to) of
      (App "theRest" [r], _) -> rest r to
      (_, App "handOf" _) -> go [":to", "hand"] "hand"
      (_, App "exile" []) -> moving e x >>= \y -> moved x (L [exiling, y]) "exile"
      (_, App "libraryOf" _) -> go [":to", "library"] "library"
      (_, App "graveyardOf" _) -> go [":to", "graveyard"] "graveyard"
      (_, App "battlefield" []) -> go ([":to", "battlefield"] ++ control) "battlefield"
      (_, App "under" [o]) -> under o >>= \u -> go ([":to", "battlefield"] ++ u) "battlefield"
      (_, App "entering" [w]) -> enteringAs w >>= \u -> go ([":to", "battlefield"] ++ u ++ control) "battlefield"
      (_, App "enteringUnder" [w, o]) -> do { u <- enteringAs w; c <- under o; go ([":to", "battlefield"] ++ u ++ c) "battlefield" }
      -- several cards put there are put in an order of the owner's choice
      -- one card goes on top without :position, as the engine's cards write it (MEASURED, 2026-12-14: with it, 10 work
      -- cards differ from theirs and 1 is the same)
      (_, App "topOf" _) -> go ([":to", "library"] ++ (if manifold e x then [":position", "top"] else [])) "library"
      (_, App "bottomOf" _) -> go [":to", "library", ":position", "bottom"] "library"
      _ -> no "destination" to
      where go ws z = moving e x >>= \y -> moved x (L (["move", y] ++ ws)) z
    control = if p == "you" then [] else [":under", p]
    under o = case o of
      App "ownerOf" _ -> return [":under", "owner"]
      _ -> (\q -> [":under", q]) <$> players e o
    enteringAs w = case w of
      App "tappedIn" [] -> return [":tapped"]
      App "attackingIn" [] -> return [":attacking"]
      App "tappedAttackingIn" [] -> return [":tapped", ":attacking"]
      App "attachedIn" [x] -> (\y -> [":attached-to", y]) <$> object e x
      App "transformedIn" [] -> return [":transformed"]
      App "countersIn" [Some _ r (App "counters" [k])] | Range a (Just b) <- r, a == b -> (\c n -> [":with-counters", c, n]) <$> counter k <*> number e a
      _ -> no "entering" w
    -- what is left of the cards that were looked at
    rest r to = do
      w <- case r of { Ref u -> return u; App "among" [Ref u] -> return u; _ -> no "rest of" r }
      z <- if M.member w (whole e) then return "library" else maybe (Left "rest in an unknown zone") return (M.lookup w (zones e))
      let left_ = L ["objects", z, conj (L ["is", fromMaybe (ref e w) (M.lookup w (whole e))] : [neg (L ["is", c]) | c <- fromMaybe [] (M.lookup w (taken e))])]
      case to of
        App "bottomRandom" _ -> plains [L ["let", "rest", left_], L ["choose-random", "order", "rest", ":count", L ["count", "rest"]], L ["move", "order", ":to", "library", ":position", "bottom"]]
        App "bottomAnyOrder" _ -> plains [L ["let", "rest", left_], L ["choose", "order", "rest", ":by", p, ":count", L ["count", "rest"], ":in-order"], L ["move", "order", ":to", "library", ":position", "bottom"]]
        App "graveyardOf" _ -> plains [L ["move", left_, ":to", "graveyard"]]
        App "handOf" _ -> plains [L ["move", left_, ":to", "hand"]]
        App "bottomOf" _ -> plains [L ["move", left_, ":to", "library", ":position", "bottom"]]
        App "exile" [] -> plains [L ["exile", left_]]
        _ -> no "destination" to
    plains xs = if used e v then Left "name of a result" else return (xs, e)
    made m = case m of
      App s [] | take 1 s == "{" -> mana m >>= \x -> return [add x []]
      App "eitherMana" [a, b] -> (\x y -> [add (L ["one-of", x, y]) []]) <$> letter a <*> letter b
      App "threeMana" [a, b, c] -> (\x y z -> [add (L ["one-of", x, y, z]) []]) <$> letter a <*> letter b <*> letter c
      App "anyColor" [Num 1] -> return [add five []]
      App "anyColor" [n] -> (\x -> [L ["for-each", "_", x, add five []]]) <$> number e n
      App "anyOneColor" [n] -> (\x -> [add five [":times", x]]) <$> number e n
      App "times" [a@(App s []), n] | take 1 s == "{" -> (\x k -> [add x [":times", k]]) <$> mana a <*> number e n
      App "times" [a, n] -> (\xs k -> [L (["for-each", "_", k] ++ xs)]) <$> made a <*> number e n
      _ -> no "mana" m
    add m more = L (["add-mana", p, m] ++ more ++ maybe [] (\o -> [":only", o]) (only_ e))
    five = L ["one-of", "W", "U", "B", "R", "G"]
    letter x = case x of { App ['{', c, '}'] [] -> return (A [c]); _ -> no "mana" x }
    create n k extra flags = case k of
      App "and" ws | Just f <- predefined ws, p == "you", null extra, null flags -> return (L [A f, n])
      App "tokenSizedTapped" xs -> create n (App "tokenSized" xs) extra (":tapped" : flags)
      App "tokenWith" (App "tokenSizedTapped" xs : gs) -> create n (App "tokenWith" (App "tokenSized" xs : gs)) extra (":tapped" : flags)
      _ -> (\y -> L (["create-tokens", n, y] ++ control ++ flags)) <$> token k extra
    predefined ws = case [w | App w [] <- ws, w /= "token"] of
      [w] -> lookup w [("Treasure", "create-treasures"), ("Food", "create-food"), ("Clue", "create-clues"), ("Blood", "create-blood"), ("Junk", "create-junk"), ("Mutagen", "create-mutagens")]
      _ -> Nothing
    token k extra = do
      (ws, size_, gs') <- described k
      let gs = gs' ++ extra
      let names_ = [w | App w [] <- ws, w /= "token"]
          ts = order [w | w <- names_, w `elem` typeWords]
          cs = [w | w <- names_, w `elem` colorWords]
          ss = [w | w <- names_, isUpper (head w), w `notElem` typeWords, w `notElem` superWords]
          supers = [w | w <- names_, w `elem` superWords]
      unless (length ws == length [() | App _ [] <- ws] && all (\w -> isUpper (head w) || w `elem` "colorless" : colorWords) names_) (Left "token description")
      when (null ss) (Left "token without a name")
      return (L (["token", quote (unwords (map (map (\c -> if c == '_' then ' ' else c)) ss))]
        ++ [L ("supertypes" : map lower supers) | not (null supers)] ++ [L ("types" : map lower ts), L ("subtypes" : map lower ss)]
        ++ [L ("colors" : map A cs) | not (null cs)] ++ size_ ++ gs))
    order ts = [t' | t' <- ["Artifact", "Enchantment", "Land", "Creature"], t' `elem` ts] ++ [t' | t' <- ts, t' `notElem` ["Artifact", "Enchantment", "Land", "Creature"]]
    described k = case k of
      App "tokenSized" [App "size" [Num a, Num b], w] -> return (concatMap colours (conjuncts w), [L ["pt", A (show a), A (show b)]], [])
      App "tokenWith" [w, g] -> do { (ws, sz, gs) <- described w; xs <- abilities g; return (ws, sz, gs ++ xs) }
      App "tokenWith" (w : g : more) -> do { (ws, sz, gs) <- described w; xs <- concat <$> mapM abilities (g : more); return (ws, sz, gs ++ xs) }
      _ -> no "token" k
    colours w = case w of { App "andColor" [a, b] -> [a, b]; _ -> [w] }
    abilities g = case g of
      App "and" xs -> concat <$> mapM abilities xs
      Ability a -> ability_ e a
      _ -> (: []) <$> keyword e g

-- Abilities ----------------------------------------------------------------------------------------------------

ability_ :: E -> Ability -> C [Sx]
ability_ e a = case form a of
  Keyword k -> do { need (null (gate a) && null (limits a) && null (body a)); (: []) <$> keyword e k }
  Spell -> do
    need (null (gate a) && null (limits a))
    b <- effects e
    return [L ("spell" : b)]
  Triggered t -> do
    es <- event e t
    mapM (\(T p _ os e') -> do { g <- gated e'; l <- mapM triggerLimit (limits a); b <- effects e'; return (L (["triggered", p] ++ concat l ++ os ++ [x | null os, whence (body a), x <- [":zone", "graveyard"]] ++ g ++ b)) }) es
  Activated c | (App "spendOnlyOn" [Some v _ k] : _, rest) <- partition ((== "spendOnlyOn") . headOf) (limits a), not (used e v) -> do
    p <- preds e (conjuncts k)
    need (only_ e == Nothing && "addMana" `elem` map kindOf (body a))
    ability_ e {only_ = Just (conj ["spell", p])} a {limits = rest}
  Activated c -> do
    (l, conds) <- foldM activeLimit ([], []) (limits a)
    g <- gates e (map Right (gate a) ++ map Left conds)
    case c of
      [Act _ _ (App f [n])] | f `elem` ["loyaltyUp", "loyaltyDown"] -> do
        need (null l && null g)
        x <- number e n
        b <- effects e
        case x of
          A k -> return [L (["loyalty-ability", A ((if f == "loyaltyUp" then "+" else "-") ++ k)] ++ b)]
          _ -> Left "loyalty cost"
      _ -> do
        (xs, z, e') <- cost e c
        b <- effects e'
        let zone_ = if isJust z then z else if whence (body a) then Just "graveyard" else Nothing
        return [L (["activated", L ("cost" : xs)] ++ l ++ maybe [] (\y -> [":zone", y]) zone_ ++ g ++ b)]
  Static -> do
    need (null (limits a) && null (targets a) && modes a == Nothing)
    g <- mapM (condition e) (gate a)
    -- "x" in a static ability is always the current value
    (e', b) <- case body a of { Let t : rest -> do { n <- number e t; return (e {ex = Just n}, rest) }; b -> return (e, b) }
    concat <$> mapM (static e' g) b
  AsEnters -> do
    need (null (gate a) && null (limits a) && null (targets a))
    b <- block e {entering_ = True} (body a)
    return [L ["static", L ["replace", L ["enters", "_", L ["is", "this"]], L ("as-enters" : b)]]]
  Chapter c -> do
    need (null (gate a) && null (limits a))
    ks <- mapM roman (splitOn (filter (/= ' ') c))
    b <- effects e
    return [L ("chapter" : ks ++ b)]
  AdditionalCost -> Left "additional cost"
  AlternativeCost -> Left "alternative cost"
  Unread s _ _ -> Left ("unread at " ++ s)
  where
    need ok = unless ok (Left "limits on an ability")
    -- an ability that moves its own card out of the graveyard works there (113.6m)
    whence = any fromGraveyard
    fromGraveyard s = case s of
      Act _ _ (App "move" [App "this" [], _, App "from" [App "graveyardOf" [App "you" []]]]) -> True
      Block _ b -> whence b
      May _ _ b -> whence b
      If _ _ x y -> whence (x ++ y)
      _ -> False
    effects given_ = do
      let e' = given_ {resolving = True}
      t <- mapM (target_ e') (targets a)
      let e'' = chosen (targets a) e'
      (b, after) <- run e'' (body a)
      m <- maybe (return []) (choice after) (modes a)
      when (null t && null b && null m) (Left "empty ability")
      return (t ++ b ++ m)
    choice e' (r, ms) = do
      n <- case r of
        Range (Num 1) (Just (Num 1)) -> return []
        Range (Num x) (Just (Num y)) | x == y -> return [":count", A (show x)]
        Range (Num 0) (Just (Num y)) -> return [":up-to", A (show y)]
        Range (Num 1) Nothing -> return [":one-or-more"]
        Range (Num 1) (Just (Num 2)) | length ms == 2 -> return [":one-or-more"]
        _ -> Left "number of modes"
      xs <- mapM (\(ts, b) -> do { t <- mapM (target_ e') ts; y <- block (chosen ts e') b; return (L ("mode" : t ++ y)) }) ms
      return [L ("choose-one" : n ++ xs)]
    gated e' = gates e' (map Right (gate a))
    gates _ [] = return []
    gates e' cs = do { xs <- mapM (condition e' . either id id) cs; return [":if", case xs of { [x] -> x; _ -> L ("and" : xs) }] }
    triggerLimit l = case l of
      App "triggersOnceEachTurn" [] -> return [":once-each-turn"]
      _ -> no "limit" l
    activeLimit (l, cs) x = case x of
      App "activate" [App "asSorcery" []] -> return (l ++ [":sorcery"], cs)
      App "activate" [App "onceEachTurn" []] -> return (l ++ [":once-each-turn"], cs)
      App "activate" [App "inYourTurn" []] -> return (l ++ [":your-turn"], cs)
      App "activate" [App "whenTrue" [c]] -> return (l, cs ++ [c])
      App "activate" [App "and" ys] -> foldM activeLimit (l, cs) [App "activate" [y] | y <- ys]
      App "rule" [App "exhaust" []] -> return (l ++ [":exhaust"], cs)
      App "rule" [App "power-up" []] -> return (l ++ [":power-up"], cs)
      _ -> no "limit" x

roman :: String -> C Sx
roman s = maybe (Left "chapter number") (return . A . show) (lookup s (zip ["I", "II", "III", "IV", "V", "VI"] [1 :: Int ..]))

splitOn :: String -> [String]
splitOn s = case break (== ',') s of { (a, _ : b) -> a : splitOn b; (a, []) -> [a] }

-- | One statement of a static ability, and the conditions it stands under.
static :: E -> [Sx] -> Stmt -> C [Sx]
static e g s = case s of
  -- "costs less if it targets ...": what is targeted belongs to the description of the spell
  If v (App "targetsThat" [App "this" [], Some w _ k]) [Lasting u (App "always" []) (App "this" []) [App "costsLess" [m]]] [] | not (any (used e) [v, w, u]), null g, not (playerish k) -> do
    p <- preds e (conjuncts k)
    xs <- changes e (App "this" []) [App "costsLess" [m]]
    return [L ["static", ":zone", "stack", L ["cost-reduction", conj [L ["is", "this"], L ["targets", p]], n]] | L [_, _, n] <- xs]
  If v c a b | not (used e v) -> do
    q <- condition e c
    x <- concat <$> mapM (static e (g ++ [q])) a
    y <- concat <$> mapM (static e (g ++ [neg q])) b
    return (x ++ y)
  Lasting v w o cs | not (used e v) -> do
    q <- case w of { App "always" [] -> return []; App "while" [c] -> (: []) <$> condition e c; _ -> no "duration" w }
    rs <- changes e o cs
    let onStack = o == App "this" [] && any ((`elem` ["costsLess", "costsMore", "costsLessForEach", "cantBeCountered"]) . headOf) cs
    return [L (["static"] ++ [x | onStack, x <- [":zone", "stack"]] ++ iff (g ++ q) ++ rs)]
  Fact v t | not (used e v) -> fact t
  Act v (App "you" []) t | not (used e v) -> fact t
  Block v b | not (used e v) -> concat <$> mapM (static e g) b
  May v (App "you" []) [Act _ (App "you" []) t] | not (used e v) -> case t of
    App "castAsFlash" [Every _ k] -> (\p -> [L (["static"] ++ iff g ++ [L ["affect", "you", L ["flash-for", p]]])]) <$> preds e (conjuncts k)
    App "play" [Every _ (App "Land" []), App "from" [App "graveyardOf" [App "you" []]]] -> return [L (["static"] ++ iff g ++ [L ["affect", L ["cards-in", "you", "graveyard"], L ["may-play", ":lands"]]])]
    _ -> no "static may" t
  _ -> Left ("static " ++ kindOf s)
  where
    iff cs = case cs of { [] -> []; [c] -> [":if", c]; _ -> [":if", L ("and" : cs)] }
    entering x change = do
      p <- case x of
        App "this" [] -> return [L ["is", "this"]]
        Every w k | not (used e w) -> (\q -> [q | q /= "any"]) <$> preds e (conjuncts k)
        _ -> no "entering" x
      return [L ["static", L (["replace", L (["enters", "_"] ++ p)] ++ iff g ++ [L ["modify", change]])]]
    fact t = case t of
      App "entersTapped" [x] -> entering x "tapped"
      App "entersWith" [x, Some _ r (App "counters" [k])] | Range a (Just b) <- r, a == b -> do { c <- counter k; n <- number e a; entering x (L ["with-counters", c, n]) }
      App "entersWithEach" [x, Some _ r (App "counters" [k]), m] | Range a (Just b) <- r, a == b -> do
        c <- counter k
        n <- number e m
        q <- if a == Num 1 then return n else (\y -> L ["*", y, n]) <$> number e a
        entering x (L ["with-counters", c, q])
      App "controlsIt" [p, x] -> (\q o -> [L (["static"] ++ iff g ++ [L ["affect", o, L ["control", q]]])]) <$> players e p <*> object e x
      App "powerEqual" [App "this" [], n] | (_, y) <- printed e, number_ y -> (\m -> [L (["static"] ++ iff g ++ [L ["affect", "this", L ["cda-pt", m, A y]]])]) <$> number e n
      App "toughnessEqual" [App "this" [], n] | (y, _) <- printed e, number_ y -> (\m -> [L (["static"] ++ iff g ++ [L ["affect", "this", L ["cda-pt", A y, m]]])]) <$> number e n
      App "pTEqual" [x, n] -> do { o <- object e x; m <- number e n; return [L (["static"] ++ iff g ++ [L ["affect", o, L ["cda-pt", m, m]]])] }
      _ -> no "static" t

-- | A name that is bound and never read goes: the engine wants "_" there, or nothing.
tidy :: Sx -> Sx
tidy x = if y == x then x else tidy y
  where
    y = go x
    counts = M.fromListWith (+) [(a, 1 :: Int) | a <- atoms x]
    atoms s = case s of { A a -> [a]; L xs -> concatMap atoms xs }
    bindings s = case s of { L [A "as", A v, b] -> v : bindings b; L xs -> concatMap bindings xs; _ -> [] }
    results = M.fromListWith (+) [(v, 1 :: Int) | v <- bindings x]
    unread v = M.lookup v results == M.lookup v counts
    size_ v s = length (filter (== v) (atoms s))
    -- a value used once, at once, is written where it is used
    inline ss = case ss of
      L [A "let", A v, b] : s@(L (A f : _)) : rest | v `elem` ["n", "m"], size_ v s == 1, M.lookup v counts == Just 2, null [() | "permanents" <- atoms s], f `notElem` ["together", "for-each", "if", "may", "effect", "delayed", "reflexive"] -> replace_ v b s : inline rest
      L (A ":caster" : _) : _ -> ss
      A ":caster" : A "_" : rest -> inline rest
      s : rest -> s : inline rest
      [] -> []
    replace_ v b s = case s of { A a | a == v -> b; L xs -> L (map (replace_ v b) xs); _ -> s }
    once a = M.lookup a counts == Just 1 && case a of { 'v' : d@(c : _) -> isDigit c && dropWhile isDigit d `elem` ["", "new", "newnew", "all"]; _ -> a `elem` ["gone", "card", "attacker"] }
    go s = case s of
      L [A "as", A v, b] | unread v -> go b
      L [A "attacks", A "attacker", b] | once "attacker" -> L ["attacks", "_", b]
      L (A "card" : xs) -> L ("card" : map go xs)
      A a | once a -> "_"
      A _ -> s
      L xs -> L (inline (map go xs))

-- Cards --------------------------------------------------------------------------------------------------------

-- | A card from its layout and its faces.
convert :: String -> String -> [(Header, [Ability])] -> C Sx
convert oid layout hs = case hs of
  [(h, as)] | layout /= "flip" -> do { xs <- printedFace h as; return (L ("card" : quote (named_ h) : idOf : xs)) }
  [(h, as), (h', as')]
    | layout == "split" -> do
        xs <- printedFace h as
        ys <- printedFace h' as'
        return (L ["card", quote (named_ h ++ " // " ++ named_ h'), idOf, part "half" h xs, part "half" h' ys])
    | Just (field, more) <- lookup layout [("transform", ("back-face", [])), ("modal_dfc", ("back-face", [L ["layout", "modal-dfc"]])), ("adventure", ("adventure", [])), ("prepare", ("prepare-spell", []))] -> do
        xs <- printedFace h as
        ys <- printedFace h' as'
        return (L (["card", quote (named_ h), idOf] ++ more ++ xs ++ [part field h' ys]))
  _ -> Left ("layout " ++ layout)
  where
    idOf = L ["oracle-id", quote oid]
    part f h xs = L (f : quote (named_ h) : xs)

printedFace :: Header -> [Ability] -> C [Sx]
printedFace h given_ = do
  let as = map plainNames given_
      exiles = [v | a <- as, v <- abilityDefs a, v `elem` concat [abilityUses b | b <- as, v `notElem` abilityDefs b]]
      remembered = "exiledWithSelf" `elem` concatMap heads_ as || not (null exiles)
      e = E { names = naming as, sub = M.empty, amounts = [], gone = M.empty, goneThis = Nothing, goneHost = Nothing, zones = M.empty, taken = M.empty, ex = Nothing
            , searching = False, done_ = M.empty, entering_ = False, title_ = named_ h, printed = (power_ h, toughness_ h), sets = [], whole = M.empty
            , attacker = Nothing, only_ = Nothing, linked = if remembered then Just exiles else Nothing, anyTarget = [], together = False, resolving = False, delayed_ = False }
      -- a name of another ability can only be what was exiled there
      local a = if null exiles then e else e {sub = M.fromList [(v, "(linked)") | v <- exiles, v `notElem` abilityDefs a], sets = exiles, zones = M.fromList [(v, "exile") | v <- exiles]}
      (extra, rest_) = partition ((== AdditionalCost) . form) as
      overloaded = not (null [() | Ability_ {form = Keyword (App "kwCost" [App "overload" [], _])} <- as])
  unless (null [() | a <- as, v <- abilityDefs a, v `elem` exiles, not (exiledBy v a)]) (Left "name from another ability")
  -- what is paid besides is part of the spell, or of the card when it is a permanent
  (header_, e1) <- case extra of
    [] -> return ([], e)
    [a] | null (gate a), null (limits a) -> do { (xs, z, e') <- cost e (body a); when (isJust z || null xs) (Left "additional cost"); return ([L ["additional-cost", L ("cost" : xs)]], e') }
    _ -> Left "additional costs"
  let spells_ = [() | Ability_ {form = Spell} <- rest_]
      one_ a | form a == Spell, not (null header_) = (\ys -> [L ("spell" : header_ ++ xs) | L (A "spell" : xs) <- ys]) <$> ability_ e1 a
             | otherwise = ability_ (local a) a
      each a = case (form a, targets a, body a) of
        (Spell, [Target v (Range (Num 1) (Just (Num 1))) k], [s]) | overloaded, modes a == Nothing -> do
          ys <- ability_ e a {targets = [], body = [EachPlayer v k [s]]}
          return [L (["spell", ":via", "overload"] ++ xs) | L (A "spell" : xs) <- ys]
        (Spell, _, _) | overloaded -> Left "overload"
        _ -> return []
  mainPart <- concat <$> mapM one_ rest_
  overloadPart <- concat <$> mapM each rest_
  -- keywords whose rule is followed in the text of the spell
  let hasKw k = not (null [() | Ability_ {form = Keyword t} <- as, k `elem` heads_ (Ability_ (Keyword t) [] [] [] [] Nothing)])
      inSpell x = case x of
        L (A "spell" : ys) -> L ("spell" : (if hasKw "entwine" then map entwined ys else ys) ++ ["(paradigm)" | hasKw "paradigm"] ++ ["(cipher)" | hasKw "cipher"])
        _ -> x
      entwined y = case y of { L (A "choose-one" : ys) -> L ("choose-one" : ":entwine" : ys); _ -> y }
      xs = map (tidy . inSpell) ((if null spells_ then header_ else []) ++ mainPart ++ overloadPart)
  return ([L ["cost", A (manaCost h)] | not (null (manaCost h))]
    ++ list "supertypes" (superTypes h) ++ list "types" (cardTypes h) ++ list "subtypes" (subTypes h)
    ++ list "colors" (indicator h)
    -- a * is defined by an ability (604.3), which the engine applies over a base of 0
    ++ [L ["pt", A (star (power_ h)), A (star (toughness_ h))] | all (\s -> plainNumber s || s == "*") [power_ h, toughness_ h], not (null (power_ h))]
    ++ [L ["loyalty", A (loyalty_ h)] | plainNumber (loyalty_ h)]
    ++ xs)
  where
    list f s = [L (f : map A (words s)) | not (null s)]
    plainNumber = number_
    star s = if s == "*" then "0" else s
    exiledBy v a = v `elem` concatMap exiled (body a ++ maybe [] (concatMap snd . snd) (modes a))
    exiled s = case s of
      Act v _ (App "move" [_, App "exile" []]) -> [v]
      Act v _ (App "exileTop" _) -> [v]
      May _ _ b -> concatMap exiled b
      If _ _ x y -> concatMap exiled (x ++ y)
      EachPlayer _ _ b -> concatMap exiled b
      _ -> []

number_ :: String -> Bool
number_ s = not (null s) && all isDigit (dropWhile (== '-') s)

-- | "{$1 = controllerOf(host)}": a name for something that has a description. The description replaces the name.
plainNames :: Ability -> Ability
plainNames a = mapAbility strip a
  where
    found = M.fromList (concatMap aliases (termsOf a))
    aliases t = case t of { As v k -> (v, k) : aliases k; App _ xs -> concatMap aliases xs; Some _ _ k -> aliases k; Every _ k -> aliases k; _ -> [] }
    strip t = case t of
      As _ k -> strip k
      Ref v | Just k <- M.lookup v found -> strip k
      App f xs -> App f (map strip xs)
      Some v (Range m n) k -> Some v (Range (strip m) (fmap strip n)) (strip k)
      Every v k -> Every v (strip k)
      Ability b -> Ability (mapAbility strip b)
      _ -> t

heads_ :: Ability -> [String]
heads_ = concatMap go . termsOf
  where go t = case t of { App f xs -> f : concatMap go xs; Some _ _ k -> go k; Every _ k -> go k; As _ k -> go k; Ability b -> heads_ b; _ -> [] }

termsOf :: Ability -> [Term]
termsOf a = inForm ++ gate a ++ limits a ++ [k | Target _ _ k <- allTargets a] ++ concatMap go (body a ++ maybe [] (concatMap snd . snd) (modes a))
  where
    inForm = case form a of { Triggered t -> [t]; Keyword t -> [t]; Activated c -> concatMap go c; _ -> [] }
    go s = case s of
      Act _ p t -> [p, t]
      Fact _ t -> [t]
      Choose _ p (Range m n) k -> p : m : maybe id (:) n [k]
      May _ p b -> p : concatMap go b
      If _ c x y -> c : concatMap go (x ++ y)
      EachPlayer _ p b -> p : concatMap go b
      Times n b -> n : concatMap go b
      Lasting _ w o cs -> w : o : cs
      Later _ t ts b -> t : [k | Target _ _ k <- ts] ++ concatMap go b
      Replace _ t b -> t : concatMap go b
      Let t -> [t]
      Block _ b -> concatMap go b

mapAbility :: (Term -> Term) -> Ability -> Ability
mapAbility f a = a { form = inForm (form a), gate = map f (gate a), limits = map f (limits a), targets = map tg (targets a), body = map go (body a)
                   , modes = fmap (\(r, ms) -> (rg r, [(map tg ts, map go b) | (ts, b) <- ms])) (modes a) }
  where
    inForm x = case x of { Triggered t -> Triggered (f t); Keyword t -> Keyword (f t); Activated c -> Activated (map go c); _ -> x }
    tg (Target v r k) = Target v (rg r) (f k)
    rg (Range m n) = Range (f m) (fmap f n)
    go s = case s of
      Act v p t -> Act v (f p) (f t)
      Fact v t -> Fact v (f t)
      Choose v p r k -> Choose v (f p) (rg r) (f k)
      May v p b -> May v (f p) (map go b)
      If v c x y -> If v (f c) (map go x) (map go y)
      EachPlayer v p b -> EachPlayer v (f p) (map go b)
      Times n b -> Times (f n) (map go b)
      Lasting v w o cs -> Lasting v (f w) (f o) (map f cs)
      Later v t ts b -> Later v (f t) (map tg ts) (map go b)
      Replace v t b -> Replace v (f t) (map go b)
      Let t -> Let (f t)
      Block v b -> Block v (map go b)
