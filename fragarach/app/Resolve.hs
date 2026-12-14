-- Reads build/abilities_*.tsv (ability, has-reference flag, tree or "-", text) on stdin. Prints counts; with an
-- argument, also writes every decision to that file, for reading samples of the work set.
module Resolve (main) where

import Data.Function (on)
import Data.List (groupBy, intercalate)
import qualified Data.Map.Strict as M
import PGF (readExpr)
import Refs
import Tree (shown, tree)
import System.Environment (getArgs)

split :: String -> [String]
split s = case break (== '\t') s of
  (a, _ : b) -> a : split b
  (a, []) -> [a]

main :: IO ()
main = do
  args <- getArgs
  rows <- map split . lines <$> getContents
  let face = reverse . dropWhile (/= '/') . reverse . head
      faces = map (groupBy ((==) `on` head)) (groupBy ((==) `on` face) rows)
      done = [(r, e, rs) | f <- faces
                         , let trees = [[if t == "-" then Nothing else tree [n, k] <$> readExpr t | (k, [_, _, t, _]) <- zip [0 ..] a] | (n, a) <- zip [0 ..] f]
                         , (a, es, rss) <- zip3 f trees (resolve trees)
                         , (r, e, rs) <- zip3 a es rss]
      results = [(r, x) | (r, _, rs) <- done, x <- rs]
      count xs = M.fromListWith (+) [(x, 1 :: Int) | x <- xs]
      table name xs = mapM_ (\(k, n) -> putStrLn (name ++ ": " ++ k ++ "\t" ++ show n)) (M.toList (count xs))
      flagged = [(e, rs) | (_ : "1" : _, e, rs) <- done]
      status (Nothing, _) = "1 not parsed"
      status (_, []) = "5 parsed, no reference leaf"
      status (_, rs) | all ((== Bound) . outcome) rs = "2 parsed, every reference bound"
                     | all ((`elem` [Bound, ByRule]) . outcome) rs = "2b parsed, every reference bound, some by rule"
                     | any ((== Ambiguous) . outcome) rs = "3 parsed, some reference ambiguous"
                     | otherwise = "4 parsed, some reference unbound or blocked"
  table "reference" [show (outcome x) ++ ", " ++ place x | (_, x) <- results]
  table "set-aside sentence" (map status flagged)
  case args of
    [f] -> writeFile f (unlines [intercalate "\t" [show (outcome x), place x, shown (reference x), intercalate " | " (candidates x), last r, head r] | (r, x) <- results])
    _ -> return ()
