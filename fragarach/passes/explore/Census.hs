-- | Exploration: every use of a word in the complete core programs: card, the place it stands in, the word and its arity.
-- passes/explore/sorts.py reads this and infers one sort per word.
module Main (main) where

import Core
import Face

terms :: Stmt -> [(String, Term)]
terms s = case s of
  Act _ p a -> [("player", p), ("act", a)]
  Fact _ a -> [("fact", a)]
  Choose _ p r k -> ("player", p) : rng r ++ [("kind", k)]
  May _ p b -> ("player", p) : concatMap terms b
  If _ c a b -> ("cond", c) : concatMap terms (a ++ b)
  EachPlayer _ p b -> ("each", p) : concatMap terms b
  Times n b -> ("number", n) : concatMap terms b
  Lasting _ w o cs -> [("duration", w), ("subject", o)] ++ map ((,) "change") cs
  Later _ e ts b -> ("event", e) : concatMap tgt ts ++ concatMap terms b
  Replace _ e b -> ("would", e) : concatMap terms b
  Let x -> [("number", x)]
  Block _ b -> concatMap terms b

rng :: Range -> [(String, Term)]
rng (Range a b) = ("number", a) : [("number", x) | Just x <- [b]]

tgt :: Target -> [(String, Term)]
tgt (Target _ r k) = rng r ++ [("kind", k)]

ofAbility :: Ability -> [(String, Term)]
ofAbility a = formT ++ map ((,) "cond") (gate a) ++ map ((,) "limit") (limits a) ++ concatMap tgt (targets a) ++ concatMap terms (body a)
  ++ maybe [] (\(r, ms) -> rng r ++ concat [concatMap tgt t ++ concatMap terms b | (t, b) <- ms]) (modes a)
  where formT = case form a of { Triggered t -> [("event", t)]; Activated c -> concatMap terms c; Keyword k -> [("keyword", k)]; _ -> [] }

-- | Every use of a head: the place it stands in (a parent's argument, or a slot of a statement), itself, its arity.
uses :: (String, Term) -> [(String, String, Int)]
uses (w, t) = case t of
  App f xs -> (w, f, length xs) : concat [uses (if f `elem` ["and", "or", "not"] then w else f ++ "/" ++ show i, x) | (i, x) <- zip [0 :: Int ..] xs]
  Num _ -> [(w, "#number", 0)]
  Ref _ -> [(w, "#name", 0)]
  Some _ r k -> (w, "#some", 1) : concatMap uses (rng r) ++ uses ("kind", k)
  Every _ k -> (w, "#every", 1) : uses ("kind", k)
  As _ k -> uses (w, k)
  Ability a -> (w, "#ability", 0) : concatMap uses (ofAbility a)

main :: IO ()
main = do
  cs <- cards . map row . lines <$> getContents
  mapM_ putStrLn [show k ++ "\t" ++ w ++ "\t" ++ f ++ "/" ++ show n | (k, (_, fs)) <- zip [0 :: Int ..] cs, all (null . snd) fs, (w, f, n) <- concatMap uses (concatMap ofAbility (concatMap fst fs))]
