-- | Reads build/cards_*.tsv on stdin: one line per unit with its card, face, type line, ability, kind, label, tree
-- and text. Joins the sentences of each card into one program and says what is missing where that fails.
-- Prints counts; with an argument, also writes the programs there.
module Compile (main) where

import Data.List (intercalate, nub, partition, sortOn)
import qualified Data.Map.Strict as M
import System.Environment (getArgs)
import Core
import Face

main :: IO ()
main = do
  args_ <- getArgs
  all_ <- cards . map row . lines <$> getContents
  let gapsOf (_, fs) = nub (concatMap snd fs)
      (whole, broken) = partition (null . gapsOf) all_
      abilities = [null (snd a) | (_, fs) <- all_, a <- fs]
      put k v = putStrLn (k ++ "\t" ++ show v)
      allParsed = [c | c@(rs, _) <- all_, all ((/= "-") . source) rs]
      table name_ xs = mapM_ (\(k, v) -> put (name_ ++ k) v) (sortOn (negate . snd) (M.toList (M.fromListWith (+) [(x, 1 :: Int) | x <- xs])))
  put "cards with text" (length all_)
  put "cards with every sentence parsed" (length allParsed)
  put "cards compiled" (length whole)
  let wordy = [c | c@(rs, _) <- all_, any ((`notElem` ["keyword", "frame"]) . sort_) rs]
      unread (rs, _) = length (nub [text_ r | r <- rs, source r == "-"])
  put "cards with more than keywords" (length wordy)
  put "cards with more than keywords, compiled" (length (filter (null . gapsOf) wordy))
  mapM_ (\(k, p) -> put ("cards with " ++ k ++ " unparsed") (length (filter (p . unread) all_))) [("one sentence", (== 1)), ("two sentences", (== 2)), ("more sentences", (> 2))]
  put "faces compiled" (length (filter id abilities))
  table "cards missing: " (concatMap gapsOf broken)
  table "parsed cards missing: " (concatMap gapsOf [c | c <- allParsed, not (null (gapsOf c))])
  case args_ of
    [f] -> writeFile f (unlines [ intercalate "\n" (("== " ++ title (head rs) ++ (if null (gapsOf c) then "" else "   INCOMPLETE: " ++ intercalate ", " (gapsOf c)))
                                     : map (("   | " ++) . text_) rs ++ concat (zipWith (++) ([] : repeat ["-- other face"]) [face as | (as, _) <- fs])) ++ "\n" | c@(rs, fs) <- all_])
    _ -> return ()
