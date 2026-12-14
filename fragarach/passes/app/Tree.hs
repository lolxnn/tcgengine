-- | Parsed trees whose nodes know their place. Two nodes are equal if they say the same thing, wherever they stand.
module Tree (Tree (..), Path, tree, shown, nodes) where

import PGF (Expr, showCId, showExpr, unApp)

type Path = [Int]

data Tree = Tree {path :: Path, name :: String, args :: [Tree]}

instance Eq Tree where
  Tree _ f xs == Tree _ g ys = f == g && xs == ys

instance Show Tree where
  show = shown

-- | Number the nodes of a tree, below the given place.
tree :: Path -> Expr -> Tree
tree p e = case unApp e of
  Just (f, xs) -> Tree p (showCId f) [tree (p ++ [n]) x | (n, x) <- zip [0 ..] xs]
  Nothing -> Tree p (showExpr [] e) []

shown :: Tree -> String
shown (Tree _ f xs) = unwords (f : [if null (args x) then name x else "(" ++ shown x ++ ")" | x <- xs])

nodes :: Tree -> [Tree]
nodes t = t : concatMap nodes (args t)
