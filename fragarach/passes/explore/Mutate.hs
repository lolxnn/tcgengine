-- | Programs the corpus does not contain, made from the ones it does: a subterm of one ability is put in a slot of another.
-- This is the generator of the property tests (docs/design/plan.md, phase 1). It draws only from what the language already
-- has words for, and it tests whether those words combine: a slot that takes "2" should also take "the number of Elves".
--
-- * A slot is a place in a program: a slot of a statement ("act", "kind", "number", ...) or an argument of a word ("draw/0").
-- * Each slot has a sort, inferred by majority from the slots of statements, whose sort is fixed ("kind", "number", ...):
--   a word takes the sort of the slots it stands in most, a slot the sort of the words that stand in it most. `typed` then
--   refuses what still does not fit.
-- * A conjunction or disjunction moves as a whole and is not entered: putting an adjective where its noun stood leaves a
--   description without a noun, which the IR cannot tell from a description that has one (docs/reports/generated-11.md).
-- * Only subterms that neither define nor use a name are moved, and only such subterms are replaced, so every name stays defined
--   before it is used.
module Mutate (stable, Slot (..), slots, sorts, Cell, cellsOf, headOf) where

import Data.Bits (xor)
import Data.Char (ord)
import Data.List (nub, sortOn)
import qualified Data.Map.Strict as M
import Core hiding (ability, range, stmt, target)

-- | A place in an ability, what stands there, and how to put something else there.
data Slot = Slot { place :: String, here :: Term, put :: Term -> Ability }

-- | The head of a term, as the census names it: a word, a number, or a mana cost (all costs are one head).
headOf :: Term -> String
headOf t = case t of { App ('{' : _) [] -> "#mana"; App f _ -> f; Num _ -> "#number"; Ref _ -> "#name"; Some {} -> "#some"; Every {} -> "#every"; As {} -> "#as"; Ability _ -> "#ability" }

-- | No name defined, none used: it can move anywhere.
closed :: Term -> Bool
closed t = null (termDefs t) && null (termUses t) && noAbility t
  where noAbility x = case x of { App _ xs -> all noAbility xs; Ability _ -> False; _ -> True }

slots :: Ability -> [Slot]
slots a = concat
  [ case form a of
      Triggered t -> deep "event" t (\x -> a {form = Triggered x})
      Keyword t -> deep "keyword" t (\x -> a {form = Keyword x})
      Activated c -> [Slot p t (\x -> a {form = Activated (f x)}) | Slot' p t f <- stmts c]
      _ -> []
  , [Slot p t (\x -> a {gate = f x}) | Slot' p t f <- list (\g -> deep' "cond" g id) (gate a)]
  , [Slot p t (\x -> a {limits = f x}) | Slot' p t f <- list (\g -> deep' "limit" g id) (limits a)]
  , [Slot p t (\x -> a {targets = f x}) | Slot' p t f <- list target (targets a)]
  , [Slot p t (\x -> a {body = f x}) | Slot' p t f <- stmts (body a)] ]
  where deep p t set = [Slot q x (set . f) | Slot' q x f <- deep' p t id]

-- | The same, inside: a place, what stands there, and how to rebuild the whole from a new term.
data Slot' a = Slot' String Term (Term -> a)

deep' :: String -> Term -> (Term -> a) -> [Slot' a]
deep' p t set = here_ ++ case t of
  App f xs | f `notElem` ["and", "or", "not"] -> concat [deep' (f ++ "/" ++ show i) x (\y -> set (App f (at i y xs))) | (i, x) <- zip [0 :: Int ..] xs]
  _ -> []
  where here_ = [Slot' p t set | closed t]

at :: Int -> a -> [a] -> [a]
at i y xs = take i xs ++ [y] ++ drop (i + 1) xs

list :: (a -> [Slot' a]) -> [a] -> [Slot' [a]]
list f xs = concat [[Slot' p t (\y -> at i (g y) xs) | Slot' p t g <- f x] | (i, x) <- zip [0 :: Int ..] xs]

range :: Range -> [Slot' Range]
range (Range lo hi) = deep' "number" lo (\y -> Range y hi) ++ maybe [] (\h -> deep' "number" h (Range lo . Just)) hi

target :: Target -> [Slot' Target]
target (Target v r k) = [Slot' p t (\y -> Target v (f y) k) | Slot' p t f <- range r] ++ deep' "kind" k (Target v r)

stmts :: [Stmt] -> [Slot' [Stmt]]
stmts = list stmt

stmt :: Stmt -> [Slot' Stmt]
stmt s = case s of
  Act v p x -> deep' "player" p (\y -> Act v y x) ++ deep' "act" x (Act v p)
  Fact v x -> deep' "fact" x (Fact v)
  Choose v p r k -> deep' "player" p (\y -> Choose v y r k) ++ [Slot' q t (\y -> Choose v p (f y) k) | Slot' q t f <- range r] ++ deep' "kind" k (Choose v p r)
  May v p b -> deep' "player" p (\y -> May v y b) ++ inner (May v p) b
  If v c x y -> deep' "cond" c (\z -> If v z x y) ++ inner (\z -> If v c z y) x ++ inner (If v c x) y
  EachPlayer v k b -> deep' "each" k (\y -> EachPlayer v y b) ++ inner (EachPlayer v k) b
  Times n b -> deep' "number" n (`Times` b) ++ inner (Times n) b
  Lasting v w o cs -> deep' "duration" w (\y -> Lasting v y o cs) ++ deep' "subject" o (\y -> Lasting v w y cs) ++ [Slot' q t (Lasting v w o . f) | Slot' q t f <- list (\c -> deep' "change" c id) cs]
  Later v e ts b -> deep' "event" e (\y -> Later v y ts b) ++ [Slot' q t (\y -> Later v e (f y) b) | Slot' q t f <- list target ts] ++ inner (Later v e ts) b
  Replace v e b -> deep' "would" e (\y -> Replace v y b) ++ inner (Replace v e) b
  Let x -> deep' "number" x Let
  Block v b -> inner (Block v) b
  where inner wrap b = [Slot' q t (wrap . f) | Slot' q t f <- stmts b]

-- | The sort of each place, by majority (as `sorts.py` does for the census). Places that meet no seeded word are their own sort.
sorts :: [Ability] -> M.Map String String
sorts as = go (30 :: Int) seed
  where
    uses = M.fromListWith (+) [((place s, headOf (here s)), 1 :: Int) | a <- as, s <- slots a]
    seed = M.fromList [(p, M.findWithDefault p p fixed) | (p, _) <- M.keys uses]
    fixed = M.fromList [("would", "event"), ("each", "kind"), ("subject", "object")]
    seeded p = '/' `notElem` p
    best m = fst (foldr1 (\x y -> if snd x > snd y || snd x == snd y && fst x < fst y then x else y) (M.toList m))
    go 0 ps = ps
    go n ps =
      let ws = M.map best (M.fromListWith (M.unionWith (+)) [(h, M.singleton (ps M.! p) c) | ((p, h), c) <- M.toList uses])
          ps' = M.mapWithKey (\p old -> if seeded p then old else maybe p best (M.lookup p byPlace)) ps
          byPlace = M.fromListWith (M.unionWith (+)) [(p, M.singleton (ws M.! h) c) | ((p, h), c) <- M.toList uses]
      in if ps' == ps then ps else go (n - 1) ps'

-- | A cell of the matrix: a place, and the head put there.
type Cell = (String, String)

-- | Every cell of a sort, whether the corpus fills it (the head stands in that place in some ability), and candidate
-- programs for it: an ability with a slot of that place, the donor put in. Deterministic: bases and donors are spread by a stride.
cellsOf :: [Ability] -> [(Cell, Bool, String, [(Int, Ability)])]
cellsOf as = [(cell, M.member cell filled, sortOf (fst cell), pairs cell) | cell <- cells]
  where
    srt = sorts as
    sortOf p = M.findWithDefault p p srt
    sortOfHead = M.fromListWith (M.unionWith (+)) [(headOf (here s), M.singleton (sortOf (place s)) (1 :: Int)) | a <- as, s <- slots a]
    -- Bases and donors are taken in the order of a hash of their text, not of their place in the list, so that a card more
    -- or less in the corpus changes the sample only where its own abilities come first.
    at_ = M.map (map snd . sortOn fst) (M.fromListWith (++) [(place s, [(stable (show a ++ place s ++ show (here s)), (i, s))]) | (i, a) <- zip [0 :: Int ..] as, s <- slots a])
    donors = M.map (sortOn (stable . show) . nub) (M.fromListWith (++) [(headOf (here s), [here s]) | a <- as, s <- slots a])
    filled = M.fromList [((place s, headOf (here s)), ()) | a <- as, s <- slots a]
    -- a head goes where its own sort is: the sort of the places it stands in most
    headSort = M.map (\m -> fst (foldr1 (\x y -> if snd x >= snd y then x else y) (M.toList m))) sortOfHead
    cells = [(p, h) | p <- M.keys at_, (h, sh) <- M.toList headSort, sh == sortOf p]
    pairs (p, h) = let ss = M.findWithDefault [] p at_; ds = M.findWithDefault [] h donors; n = length ss; m = length ds
                       n' = min 40 n; m' = min 40 m
                   in [(i, put s d) | j <- [0 .. min 40 (n * m) - 1], let (i, s) = ss !! (j `mod` n'), let d = ds !! ((j * 7) `mod` m'), d /= here s]

-- | A hash of a text that does not depend on the run (FNV-1a), to sample by.
stable :: String -> Int
stable = foldl (\h c -> (h `xor` ord c) * 1099511628211) (-3750763034362895579)   -- the FNV offset basis, as a 64-bit Int
