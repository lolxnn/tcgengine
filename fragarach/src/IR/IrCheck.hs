-- | The check of an IR file's card: every ability has a full typed IR, and every name is defined once, before it is used.
module IrCheck (check) where

import Data.List (nub, (\\))
import qualified Core as C
import Sexp
import Typed

-- | The card, or what is wrong with it, one line per fault.
check :: Entry -> Either String Entry
check e = case concat [wrongs a | a <- concatMap snd (faces_ e)] ++ concatMap (scope . snd) (faces_ e) of
    [] -> Right e
    ws -> Left (unlines_ [title_ e ++ ": " ++ w | w <- ws])
  where
    wrongs a = case typed a of
      Left w -> [w]
      Right (_, x) -> ["the IR has no such word: " ++ h | h <- holes x]
    scope as = ["not defined where it is used: v" ++ concatMap show v | v <- C.outOfScope as, take 1 v /= [0]] ++ ["defined twice: v" ++ concatMap show v | v <- defs \\ nub defs]
      where defs = [v | a <- as, v <- C.abilityDefs a, take 1 v /= [0]]   -- [0, n]: a name that nothing uses
    unlines_ = foldr1 (\a b -> a ++ "\n" ++ b)
