{-# OPTIONS_GHC -O0 #-}
-- Pipeline proof: read trees parsed by GF, convert them to the exported Haskell types, run a trivial
-- pass, and check that converting back gives the same tree. One tree per line on stdin, with its use
-- count: "<uses>\t<tree>".
module Passes (main) where

import qualified Data.Map.Strict as M
import Data.List (isPrefixOf)
import PGF (CId, Expr, readExpr, showCId, showExpr, unApp)
import Oracle

-- | The pass: what kind of ability a unit is. Total over the exported type, so the compiler
-- reports a missing case when the grammar gains a constructor (-Wincomplete-patterns).
kind :: GUnit -> String
kind u = case u of
  GKeywordUnit _ -> "keyword"
  GClassLevel _ _ -> "class level"
  GModalUnit _ -> "modal"
  GModalTriggered _ _ -> "modal triggered"
  GModalActivated _ _ -> "modal activated"
  GSay a -> case a of
    GActivated _ _ -> "activated"
    GTriggered _ _ -> "triggered"
    GTriggeredIf _ _ _ -> "triggered with intervening if"
    GContinue _ -> "continuation"
    GEnterAsCopy _ -> "as enters"
    GEnterAsCopyExcept _ _ -> "as enters"
    GEnterAsCopyOf _ -> "as enters"
    GEnterAsCopyOfExcept _ _ -> "as enters"
    GAsEntersMay _ -> "as enters"
    GOtherwise _ -> "continuation"
    GRestrict _ -> "restriction"
    GAdditionalCost _ -> "additional cost"
    GAdditionalCostMay _ -> "additional cost"
    GAsEnters _ -> "as enters"
    GPlain _ -> "plain"
    GIdiomAnyPlayerMayActivate -> "idiom"
    GIdiomDrawNextUpkeep -> "idiom"
    GIdiomLookAtTopAnyTime -> "idiom"
    GIdiomMayBeCommander -> "idiom"
    GIdiomMayStayTapped -> "idiom"

functions :: Expr -> [CId]
functions e = case unApp e of
  Just (f, xs) -> f : concatMap functions xs
  Nothing -> []

main :: IO ()
main = do
  rows <- map (break (== '\t')) . lines <$> getContents
  let trees = [(read n :: Int, e) | (n, _ : t) <- rows, Just e <- [readExpr t]]
      typed = [(n, e, fg e :: GUnit) | (n, e) <- trees]
      same = length [() | (_, e, u) <- typed, showExpr [] (gf u) == showExpr [] e]
      kinds = M.fromListWith (+) [(kind u, n) | (n, _, u) <- typed]
      used = M.fromListWith (+) [(showCId f, n) | (n, e, _) <- typed, f <- functions e]
      grammatical = M.filterWithKey (\f _ -> not (any (`isPrefixOf` f) lexical)) used
      lexical = ["sub_", "type_", "super_", "counter_", "mana_", "kw_", "kwc_", "kwn_", "kwnc_", "act_", "actn_"]
  putStrLn $ "trees read\t" ++ show (length trees) ++ " of " ++ show (length rows)
  putStrLn $ "identical after gf . fg\t" ++ show same
  putStrLn $ "hand-written functions used\t" ++ show (M.size grammatical)
  mapM_ (\(k, n) -> putStrLn ("units: " ++ k ++ "\t" ++ show n)) (M.toList kinds)
  mapM_ (\(k, n) -> putStrLn ("function: " ++ k ++ "\t" ++ show n)) (M.toList grammatical)
