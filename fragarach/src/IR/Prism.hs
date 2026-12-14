{-# LANGUAGE TemplateHaskell #-}
-- | A constructor as a partial isomorphism (Rendel and Ostermann, "Invertible syntax descriptions"): it can be built from
-- its fields, and matched to give them back. `prisms ''T` makes one for each constructor of T, named _Constructor, with
-- the fields as nested pairs.
module Prism (Prism (..), prisms) where

import Control.Monad (replicateM)
import Language.Haskell.TH

data Prism s a = Prism { build :: a -> s, match :: s -> Maybe a }

prisms :: Name -> Q [Dec]
prisms t = do
  i <- reify t
  case i of
    TyConI (DataD _ _ _ _ cs _) -> mapM one cs
    TyConI (NewtypeD _ _ _ _ c _) -> mapM one [c]
    _ -> fail ("prisms: not a data type: " ++ show t)
  where
    one c = case c of
      NormalC n fs -> make n (length fs)
      RecC n fs -> make n (length fs)
      _ -> fail ("prisms: write it by hand: " ++ show t)
    make n k = do
      xs <- replicateM k (newName "x")
      let pairE = case xs of { [] -> ConE '(); _ -> foldr1 (\a b -> TupE [Just a, Just b]) (map VarE xs) }
          pairP = case xs of { [] -> WildP; _ -> foldr1 (\a b -> TupP [a, b]) (map VarP xs) }
          there = LamE [pairP] (foldl AppE (ConE n) (map VarE xs))
          back = LamCaseE [Match (ConP n [] (map VarP xs)) (NormalB (ConE 'Just `AppE` pairE)) [], Match WildP (NormalB (ConE 'Nothing)) []]
      return (ValD (VarP (mkName ('_' : nameBase n))) (NormalB (ConE 'Prism `AppE` there `AppE` back)) [])
