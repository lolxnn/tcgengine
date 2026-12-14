{-# LANGUAGE OverloadedStrings #-}
-- | Keywords. Part of the engine backend (arch: fragarach.engine).
module Engine.Keyword where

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
