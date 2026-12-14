{-# LANGUAGE OverloadedStrings #-}
-- | Costs. Part of the engine backend (arch: fragarach.engine).
module Engine.Cost where

import Control.Monad (foldM, unless, when)
import Data.Char (isDigit, isUpper, toLower)
import Data.List (intercalate, isPrefixOf, isSuffixOf, partition, sortOn)
import qualified Data.Map.Strict as M
import Data.Maybe (fromMaybe, isJust)
import Data.String (IsString (..))
import Core
import Engine.Base
import Engine.Term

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
