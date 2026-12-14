-- | One face of a card: its units, joined into abilities of the core language.
module Face (Row (..), row, compileFace, faceAbilities, cards) where

import Data.Function (on)
import Data.List (groupBy, isInfixOf, nub, partition)
import qualified Data.Map.Strict as M
import PGF (readExpr)
import Core
import Elab
import Refs
import Tree (Tree (..), nodes, tree)

data Row = Row { card, title, side, types, number, sort_, label_, source, text_ :: String }

split :: String -> [String]
split s = case break (== '\t') s of { (a, _ : b) -> a : split b; (a, []) -> [a] }

row :: String -> Row
row l = case split l of
  [a, b, c, d, e, f, g, h, i] -> Row a b c d e f g h i
  _ -> error ("not a unit: " ++ take 80 l)

-- | The units of each card, with what each of its faces became.
cards :: [Row] -> [([Row], [([Ability], [String])])]
cards rows = [ (c, [compileFace n (groupBy ((==) `on` number) f) | (n, f) <- zip [0 ..] (groupBy ((==) `on` side) c)]) | c <- groupBy ((==) `on` card) rows]

-- | Labels that carry a rule which the sentence does not repeat. Like a keyword, the rule is named, not spelled out.
ruled :: [String]
ruled = ["exhaust", "power-up", "max speed", "boast", "forecast", "cohort"]

-- | One face: its abilities, and what is missing.
compileFace :: Int -> [[Row]] -> ([Ability], [String])
compileFace n lines_ = (programs, nub (concat missing ++ ["name out of scope" | not (null (outOfScope programs)), null (concat missing)] ++ ["acts on itself" | impossible programs]))
  where (programs, missing, _) = unzip3 (faceAbilities n lines_)

-- | One face, ability by ability: its program, what is missing in it, and its rows (a line of keywords is one row a
-- keyword). The face as a whole can also miss a name defined nowhere, or act on itself: `compileFace` adds those.
faceAbilities :: Int -> [[Row]] -> [(Ability, [String], [Row])]
faceAbilities n lines_ = levels [] (go (zip abilities trees))
  where
    abilities = oneSpell lines_
    -- the lines of an instant or sorcery are one spell ability (113.3a), except what is not its effect
    oneSpell ls | spell_ ls = case break effect ls of
                    (before, a : after) -> let (more, rest) = partition effect after in before ++ [concat (a : more)] ++ rest
                    _ -> ls
                | otherwise = ls
      where
        effect rs = all ((== "sentence") . sort_) rs && all ((/= "-") . source) rs && not (modalHead rs) && maybe False plainEffect (tree [] <$> (readExpr . source) (head rs))
        modalHead rs = any (("Modal" ==) . take 5 . source) rs
    plainEffect t = case t of
      Tree _ "Say" [Tree _ "Plain" [s]] -> not (castsThis s) && null [() | x <- nodes s, name x `elem` ["Static", "RatherThanCost"], o <- take 1 (args x), name x == "RatherThanCost" || name o == "Self"]
      _ -> False
    trees = [[if source r == "-" then Nothing else tree [n, a, k] <$> readExpr (source r) | (k, r) <- zip [0 ..] rs] | (a, rs) <- zip [0 ..] abilities]
    isMode rs = any ((== "mode") . sort_) rs
    -- a mode may refer to what its head said
    heads = scanl (\h (rs, t) -> if isMode rs then h else t) [] (zip abilities trees)
    inContext = [if isMode rs then h ++ t else t | (rs, h, t) <- zip3 abilities heads trees]
    rs_ = concat (concat (resolve inContext))
    env = Env (M.fromList [(path (reference r), r) | r <- rs_]) (usedBy rs_) Effect (App "you" []) [] False spell (App "you" []) Nothing
    spell = spell_ lines_
    spell_ ls = any (\t -> t `isInfixOf` concatMap types (concat (take 1 ls))) ["Instant", "Sorcery"]

    go [] = []
    go ((rs, t) : rest)
      | (ms, rest') <- span (isMode . fst) rest, not (null ms) = with (rs ++ concatMap fst ms) (withModes rs t ms) : go rest'
      | all ((== "keyword") . sort_) rs = [with [r] (build env [r] [x]) | (r, x) <- zip rs t] ++ go rest
      | otherwise = with rs (build env rs t) : go rest
    with rs (a, m) = (a, m, rs)

    build e rs t = (a {form = chapter (form a), limits = [App "rule" [App (label_ r) []] | r <- take 1 rs, label_ r `elem` ruled] ++ limits a}, unread ++ gs)
      where
        unread = ["frame" | r <- rs, sort_ r == "frame"] ++ ["not parsed" | (r, Nothing) <- zip rs t, sort_ r /= "frame"]
        known = [x | Just x <- t]
        (a, gs) | null known = (Ability_ Static [] [] [] [] Nothing, [])
                | otherwise = runElab (do
                    u <- case known of { [x] -> unitAbility e spell x; _ -> return Nothing }
                    maybe (sentences e spell (any ((`elem` ["mode", "chapter"]) . sort_) rs) known) return u)
        chapter f = case [label_ r | r <- take 1 rs, sort_ r == "chapter"] of { [l] -> Chapter l; _ -> f }

    withModes rs t ms = (h {modes = fmap (\(r, _) -> (r, [(targets m, body m) | m <- map fst built])) (modes h)}, gs ++ concatMap snd built ++ ["modes without a head" | modes h == Nothing, null gs])
      where
        (h, gs) = build env {modal = True} rs t
        built = [build env r x | (r, x) <- ms]

    -- what stands below a class level holds from that level on
    levels _ [] = []
    levels g ((a, m, rs) : as) = case [k | Fact _ (App "becomeLevel" [k]) <- body a] of
      [k] -> (a, m, rs) : levels [App "levelAtLeast" [k]] as
      _ -> (a {gate = g ++ gate a}, m, rs) : levels g as
