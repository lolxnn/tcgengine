{-# LANGUAGE OverloadedStrings #-}
-- | Programs of the core language written in the engine's card language (S-expressions). One case per construct.
-- What has no case is refused with its name: nothing is approximated.
-- The parts, in the order they depend on each other: Engine.Base, Engine.Term, Engine.Cost, Engine.Keyword,
-- Engine.Statement; this module writes the card (arch: fragarach.engine).
module Engine (Header (..), headers, convert, convertTagged, render) where

import Control.Monad (foldM, unless, when)
import Data.Char (isDigit, isUpper, toLower)
import Data.List (intercalate, isPrefixOf, isSuffixOf, partition, sortOn)
import qualified Data.Map.Strict as M
import Data.Maybe (fromMaybe, isJust)
import Data.String (IsString (..))
import Core
import Engine.Base
import Engine.Term
import Engine.Cost
import Engine.Keyword
import Engine.Statement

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
convert oid layout hs = fst <$> convertTagged oid layout [(h, [(a, "") | a <- as]) | (h, as) <- hs]

-- | `convert`, each ability with a tag; and for each form written from an ability, where it is in the card (the
-- indices from the card's list down to it) and the tags of the abilities it was written from. A draft puts each
-- ability's Oracle text above its form with this (arch: fragarach.tiers); an ability written into another's form
-- (an additional cost in the spell) shares that form's place.
convertTagged :: String -> String -> [(Header, [(Ability, String)])] -> C (Sx, [([Int], String)])
convertTagged oid layout hs = case hs of
  [(h, as)] | layout /= "flip" -> do
    (xs, ts) <- printedFace h as
    return (L ("card" : quote (named_ h) : idOf : xs), at [] 3 ts)
  [(h, as), (h', as')]
    | layout == "split" -> do
        (xs, ts) <- printedFace h as
        (ys, us) <- printedFace h' as'
        return (L ["card", quote (named_ h ++ " // " ++ named_ h'), idOf, part "half" h xs, part "half" h' ys], at [3] 2 ts ++ at [4] 2 us)
    | Just (field, more) <- lookup layout [("transform", ("back-face", [])), ("modal_dfc", ("back-face", [L ["layout", "modal-dfc"]])), ("adventure", ("adventure", [])), ("prepare", ("prepare-spell", []))] -> do
        (xs, ts) <- printedFace h as
        (ys, us) <- printedFace h' as'
        let front = 3 + length more
        return (L (["card", quote (named_ h), idOf] ++ more ++ xs ++ [part field h' ys]), at [] front ts ++ at [front + length xs] 2 us)
  _ -> Left ("layout " ++ layout)
  where
    idOf = L ["oracle-id", quote oid]
    part f h xs = L (f : quote (named_ h) : xs)
    at path from ts = [(path ++ [from + i], t) | (i, Just t) <- zip [0 ..] ts]

-- | A face's fields and forms, with the tags of the abilities each form was written from (Nothing for a printed field).
printedFace :: Header -> [(Ability, String)] -> C ([Sx], [Maybe String])
printedFace h given_ = do
  let tagged = [(plainNames a, t) | (a, t) <- given_]
      as = map fst tagged
      exiles = [v | a <- as, v <- abilityDefs a, v `elem` concat [abilityUses b | b <- as, v `notElem` abilityDefs b]]
      remembered = "exiledWithSelf" `elem` concatMap heads_ as || not (null exiles)
      e = E { names = naming as, sub = M.empty, amounts = [], gone = M.empty, goneThis = Nothing, goneHost = Nothing, zones = M.empty, taken = M.empty, ex = Nothing
            , searching = False, done_ = M.empty, entering_ = False, title_ = named_ h, printed = (power_ h, toughness_ h), sets = [], whole = M.empty
            , attacker = Nothing, only_ = Nothing, linked = if remembered then Just exiles else Nothing, anyTarget = [], together = False, resolving = False, delayed_ = False }
      -- a name of another ability can only be what was exiled there
      local a = if null exiles then e else e {sub = M.fromList [(v, "(linked)") | v <- exiles, v `notElem` abilityDefs a], sets = exiles, zones = M.fromList [(v, "exile") | v <- exiles]}
      (extraT, restT) = partition ((== AdditionalCost) . form . fst) tagged
      extra = map fst extraT
      rest_ = map fst restT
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
  mainParts <- mapM one_ rest_
  overloadParts <- mapM each rest_
  let mainPart = concat mainParts
      overloadPart = concat overloadParts
      -- the additional cost is written into the spell, so the spell's form carries its tag too
      tagOf a t = if form a == Spell && not (null header_) then intercalate "," (t : map snd extraT) else t
      tagsOf parts = concat [replicate (length p) (Just (tagOf a t)) | (p, (a, t)) <- zip parts restT]
      headerTags = [Just (intercalate "," (map snd extraT)) | not (null header_)]
  -- keywords whose rule is followed in the text of the spell
  let hasKw k = not (null [() | Ability_ {form = Keyword t} <- as, k `elem` heads_ (Ability_ (Keyword t) [] [] [] [] Nothing)])
      inSpell x = case x of
        L (A "spell" : ys) -> L ("spell" : (if hasKw "entwine" then map entwined ys else ys) ++ ["(paradigm)" | hasKw "paradigm"] ++ ["(cipher)" | hasKw "cipher"])
        _ -> x
      entwined y = case y of { L (A "choose-one" : ys) -> L ("choose-one" : ":entwine" : ys); _ -> y }
      xs = map (tidy . inSpell) ((if null spells_ then header_ else []) ++ mainPart ++ overloadPart)
      xsTags = (if null spells_ then headerTags else []) ++ tagsOf mainParts ++ tagsOf overloadParts
      fields = [L ["cost", A (manaCost h)] | not (null (manaCost h))]
        ++ list "supertypes" (superTypes h) ++ list "types" (cardTypes h) ++ list "subtypes" (subTypes h)
        ++ list "colors" (indicator h)
        -- a * is defined by an ability (604.3), which the engine applies over a base of 0
        ++ [L ["pt", A (star (power_ h)), A (star (toughness_ h))] | all (\s -> plainNumber s || s == "*") [power_ h, toughness_ h], not (null (power_ h))]
        ++ [L ["loyalty", A (loyalty_ h)] | plainNumber (loyalty_ h)]
  return (fields ++ xs, map (const Nothing) fields ++ xsTags)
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
