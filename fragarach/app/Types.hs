-- | Exploration: how many complete programs fit the typed IR, and is anything lost? Reads build/cards_*.tsv on stdin.
-- With the argument "numbers" it prints counts only: the way to run it on dev, whose text is not to be read.
module Types (main) where

import Control.Monad (unless)
import Data.List (isPrefixOf, sortOn)
import qualified Data.Map.Strict as M
import qualified Core as C
import Face
import System.Environment (getArgs)
import Typed
import Wrongs (wrongs)

main :: IO ()
main = do
  args <- getArgs
  case args of { ["show"] -> sample; ["refused"] -> refused; _ -> count }

-- | Every complete program: its number (the one `census` prints), and why its abilities are refused, one per line (empty if it fits).
refused :: IO ()
refused = do
  cs <- cards . map row . lines <$> getContents
  mapM_ putStrLn [show k ++ "\t" ++ either id (unwords . map (map (\c -> if c == ' ' then '_' else c)) . holes . snd) (typed a) ++ "\t" ++ unwords (words (unwords (C.ability (C.naming [a]) a)))
    | (k, (_, fs)) <- zip [0 :: Int ..] cs, all (null . snd) fs, a <- concatMap fst fs]

-- | Every 97th complete program in the typed IR.
sample :: IO ()
sample = do
  cs <- cards . map row . lines <$> getContents
  mapM_ putStrLn [unlines (("== " ++ title (head rs)) : concat [map ("  " ++) (C.ability (C.naming [a]) a) ++ ["  => " ++ either id (\(x, e) -> (if null (holes e) then "" else "HOLES " ++ show (holes e) ++ " ") ++ show x) (typed a)] | a <- concatMap fst fs]) | (k, (rs, fs)) <- zip [0 :: Int ..] cs, k `mod` 97 == 5, all (null . snd) fs]

count :: IO ()
count = do
  quiet <- (== ["numbers"]) <$> getArgs
  cs <- cards . map row . lines <$> getContents
  let whole = [(title (head rs), concatMap fst fs) | (rs, fs) <- cs, all (null . snd) fs]
      -- Names are printed with those of the whole card: an ability can refer to what another one did.
      one as a = case typed a of
        Left e -> Left e
        Right (x, e) | shown as (plain x) /= shown as (norm a) -> Left "law: not the same after the way back"
                     | shown as (norm (norm a)) /= shown as (norm a) -> Left "law: the canonical form is not stable"
                     | otherwise -> Right e
      shown as = C.ability (C.naming (map norm as))
      done = [(t, map (one as) as) | (t, as) <- whole]
      put k n = putStrLn (k ++ "\t" ++ show (n :: Int))
      rs_ = concatMap snd done
      full r = case r of { Right e -> null (holes e); _ -> False }
      table p xs = mapM_ (\(k, n) -> put k n) (take p (sortOn (negate . snd) (M.toList (M.fromListWith (+) [(x, 1) | x <- xs]))))
      errs = [e | Left e <- rs_]
  mapM_ (\(w, a) -> putStrLn ("wrong on purpose, " ++ w ++ "\t" ++ either id (\(_, e) -> if null (holes e) then "ACCEPTED" else "a hole, not an error: " ++ unwords (holes e)) (typed a))) wrongs
  put "complete programs" (length done)
  put "programs without a hole" (length [() | (_, rs) <- done, all full rs])
  put "abilities" (length rs_)
  put "abilities without a hole" (length (filter full rs_))
  put "abilities with one hole" (length [() | Right e <- rs_, length (holes e) == 1])
  put "abilities with more holes" (length [() | Right e <- rs_, length (holes e) > 1])
  mapM_ (\p -> put ("abilities refused, " ++ p) (length (filter (p `isPrefixOf`) errs))) ["no form", "type", "law"]
  let ps = [places e | Right e <- rs_, null (holes e)]
  put "objects, place known" (sum (map known ps))
  put "objects, this" (sum (map ofThis ps))
  put "objects, place not known" (sum (map unknownPlace ps))
  unless quiet $ do
    table 14 errs
    table 60 ["hole: " ++ h | Right e <- rs_, h <- holes e]
    mapM_ putStrLn (take 30 [">> " ++ t ++ ": " ++ e ++ "\n     " ++ unwords (words (unwords (shown as (norm a)))) ++ (case (e, typed a) of { ('l' : _, Right (x, _)) -> "\n     " ++ unwords (words (unwords (shown as (plain x)))); _ -> "" }) | ((t, rs), (_, as)) <- zip done whole, (Left e, a) <- zip rs as])
