{-# LANGUAGE OverloadedStrings #-}
-- | Granted abilities, lasting changes and durations, statements, abilities and static abilities: one
-- recursive group (an ability holds statements, which grant abilities). Part of the engine backend
-- (arch: fragarach.engine).
module Engine.Statement where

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
import Engine.Keyword

-- | Several keywords said together, or one ability.
granted :: E -> Term -> C [Sx]
granted e t = case t of
  App "and" ks -> concat <$> mapM (granted e) ks
  Ability a -> map (\x -> L ["add-ability", x]) <$> ability_ e a
  _ | "protection" `isPrefixOf` headOf t -> protection e t
    | otherwise -> (\k -> [L ["add-ability", k]]) <$> keyword e t

-- Lasting changes ----------------------------------------------------------------------------------------------

-- | The rules that a change makes for the objects it is about.
changes :: E -> Term -> [Term] -> C [Sx]
changes e o cs
  | [App "gainControl" [x]] <- cs = do { p <- players e o; y <- object e x; return [L ["affect", y, L ["control", p]]] }
  | [App "may" [App f [x]]] <- cs, o == you_, f `elem` ["play", "cast"] = do
      y <- object e x
      z <- case x of { Ref v -> maybe (Left "permission for an unknown zone") return (M.lookup v (zones e)); _ -> no "permission" x }
      return [L ["affect", y, if f == "play" then L ["may-play"] else L ["may-cast", ":from", z]]]
  | App "both" [a, b] <- o = (++) <$> changes e a cs <*> changes e b cs
  | otherwise = do
      let (rules, mods) = partition isRule cs
      rs <- mapM rule_ rules
      ms <- concat <$> mapM modification mods
      x <- if null ms then return "this" else about
      return ([L ("affect" : x : ms) | not (null ms)] ++ rs)
  where
    about = object e o
    isRule c = headOf c `elem` ["staysTapped", "doesntUntap", "costsLess", "costsMore", "costsLessForEach"]
    rule_ c = case c of
      App f [] | f `elem` ["staysTapped", "doesntUntap"] -> do { p <- match; return (L ["forbid", L ["untaps", "_", p, ":untap-step"]]) }
      App "costsLess" [m] -> do { p <- spells; n <- generic m; return (L ["cost-reduction", p, n]) }
      App "costsMore" [m] -> do { p <- spells; n <- generic m; return (L ["cost-increase", p, n]) }
      App "costsLessForEach" [m, k] -> do { p <- spells; n <- generic m; s <- set e k; return (L ["cost-reduction", p, if n == "1" then L ["count", s] else L ["*", n, L ["count", s]]]) }
      _ -> no "rule" c
    match = case o of
      Every v k | not (used e v) -> preds e (conjuncts k)
      _ -> (\x -> L ["is", x]) <$> about
    spells = case o of
      App "this" [] -> return (L ["is", "this"])
      Every v k | not (used e v), atom "spell" `elem` conjuncts k -> (\p -> conj ["spell", p]) <$> preds e (conjuncts k)
      _ -> no "cheaper" o
    generic m = case m of
      App ('{' : s) [] | (d, "}") <- span (/= '}') s, all isDigit d -> return (A d)
                       | s == "X}" -> number e (atom "x")
      _ -> Left "change of a colored cost"
    modification c = case c of
      App "gets" [App "change" [a, b]] -> (\x y -> [L ["modify-pt", x, y]]) <$> number e a <*> number e b
      App "getsForEach" [App "change" [a, b], k] -> do { s <- per k; x <- scaled a s; y <- scaled b s; return [L ["modify-pt", x, y]] }
      Ability _ -> granted e c
      App "cannot" [App "gainAnyLife" []] -> return ["(cant-gain-life)"]
      App "cannot" [App "castMoreThan" [Num n, App "spell" []]] -> return [L ["cant-cast", "any", ":more-than", A (show n)]]
      App "cannot" [App "cast" [Every v k]] | not (used e v) -> (\p -> [L ["cant-cast", p]]) <$> cardPreds e [x | x <- conjuncts k, x /= atom "spell"]
      App "becomes" [App "size" [a, b], k] -> modification (App "becomesWith" [App "size" [a, b], k])
      App "losesAllAbilities" [] -> return ["(lose-all-abilities)"]
      App "has" ks -> concat <$> mapM (granted e) ks
      App "loses" [App f []] -> return [L ["lose-ability", lower f]]
      App "cantBlock" [] -> return ["(cant-block)"]
      App "cantAttack" [] -> return ["(cant-attack)"]
      App "cantAttackOrBlock" [] -> return ["(cant-attack)", "(cant-block)"]
      App "cantBeBlocked" [] -> return ["(unblockable)"]
      App "cantBeBlockedBy" [k] -> (\p -> [L ["block-restriction", L ["not", p]]]) <$> preds e (blockers k)
      App "blocksOnly" [k] -> (\p -> [L ["can-block-only", p]]) <$> preds e (blockers k)
      App "attacksIfAble" [] -> return ["(must-attack)"]
      App "cantBeCountered" [] -> return ["(cant-be-countered)"]
      App "basePT" [App "size" [a, b]] -> (\x y -> [L ["set-base-pt", x, y]]) <$> number e a <*> number e b
      App "pTEqual" [n] -> (\x -> [L ["cda-pt", x, x]]) <$> number e n
      App "becomesWith" (App "size" [a, b] : k : ks) -> do
        x <- number e a
        y <- number e b
        as <- becoming (conjuncts k)
        gs <- concat <$> mapM (granted e) ks
        return (as ++ [L ["set-base-pt", x, y]] ++ gs)
      _ -> no "change" c
    -- only creatures block
    blockers k = case filter (/= atom "Creature") (conjuncts k) of { [] -> conjuncts k; cs' -> cs' }
    per k = case conjuncts k of
      App "counters" [c] : [App "onObject" [x]] -> (\y z -> L ["counters", y, z]) <$> object e x <*> counter c
      _ -> (\s -> L ["count", s]) <$> set e k
    scaled a s = case a of
      Num 0 -> return "0"
      Num 1 -> return s
      Num n -> return (L ["*", A (show n), s])
      _ -> no "scale" a
    becoming ws = do
      let names_ = [w | App w [] <- ws]
          ts = [w | w <- names_, w `elem` typeWords]
          cs' = [w | w <- names_, w `elem` colorWords]
          ss = [w | w <- names_, isUpper (head w), w `notElem` typeWords, w `notElem` superWords]
      unless (length names_ == length ws && length ts + length cs' + length ss == length ws) (Left "change into a description")
      -- "becomes a Golem artifact creature": what it was it stays, but for its creature types (205.1a, 205.1b)
      return ([L ("add-types" : map lower ts) | not (null ts)] ++ [L ("set-subtypes" : map lower ss) | not (null ss)] ++ [L ("set-colors" : map A cs') | not (null cs')])

duration :: E -> Term -> C Sx
duration e w = case w of
  App f [] | f `elem` ["thisTurn", "thisTurnSpan"] -> return ":end-of-turn"
           | f `elem` ["noEnd", "always"] -> return ":forever"
           | f == "untilYourNextTurn" -> return ":until-your-next-turn"
  App "forAsLongAs" [App "controls" [App "you" [], App "this" []]] -> return (L [":while", L ["holds", "this", L ["controlled-by", "you"]]])
  App "forAsLongAs" [c] -> (\x -> L [":while", x]) <$> condition e c
  _ -> no "duration" w

-- Statements ---------------------------------------------------------------------------------------------------

block :: E -> [Stmt] -> C [Sx]
block e ss = fst <$> run e ss

run :: E -> [Stmt] -> C ([Sx], E)
run e ss = case ss of
  [] -> return ([], e)
  -- "you may put a land card onto the battlefield": whoever chooses none does nothing
  May v p (Choose w q r k : b) : rest | p == q, Just r' <- orNone r, not (null b), all ((w `elem`) . stmtUses) b, isRight (set e k), not (used e v && isRight (paying p (Choose w q r k : b))) -> do
    (x, e') <- run e (Choose w q r' k : b)
    (y, e'') <- run e' {done_ = M.insert v (L ["exists", ref e w]) (done_ e')} rest
    return (x ++ y, e'')
  -- "unless they pay", "if you do": a cost paid now
  May v p b : If _ (App "not" [App "done" [Ref u]]) c [] : rest | u == v, Right x <- paying p b, not (later v rest) -> do
    c' <- block e c
    who <- players e p
    (xs, e') <- run e rest
    return (L (["unless-pays", who, L ("cost" : x)] ++ c') : xs, e')
  May v p b : rest | used e v, Right x <- paying p b -> do
    who <- players e p
    (xs, e') <- run e {done_ = M.insert v (ref e v) (done_ e)} rest
    return (L ["as", A (name e v), L ["pay", L ("cost" : x), ":by", who, ":optional"]] : xs, e')
  -- what is done with the result of something optional is as optional
  May v p b : rest | ds <- concatMap stmtDefs b, uses <- any (`elem` ds) . stmtUses, (inside, after) <- span uses rest, not (null inside), not (any uses after) -> do
    (x, e') <- stmt_ e (May v p (b ++ inside))
    (y, e'') <- run e' after
    return (x ++ y, e'')
  -- something shuffled into its owner's library: that library is shuffled, whoever does it
  s@(Act _ p (App "move" (x : App "libraryOf" [App "ownerOf" [y]] : _))) : Act w q (App "shuffle" []) : rest | x == y, p == q, not (manifold e x), not (used e w) -> do
    o <- players e (App "ownerOf" [x])
    (a, e') <- stmt_ e s
    (b, e'') <- run e' rest
    return (a ++ [L ["shuffle", o]] ++ b, e'')
  s : rest -> do
    (x, e') <- stmt_ e s
    (y, e'') <- run e' rest
    return (x ++ y, e'')
  where
    paying p b = do
      (xs, z, _) <- cost e (map (mine p) b)
      -- a card that has left the battlefield can't be paid with there
      if (isJust z && z /= Just "graveyard") || null xs || (p /= you_ && any (not . plain) xs) || (isJust (goneThis e) && any ofThis xs) then Left "not a cost" else return xs
    ofThis x = case x of { L [_, _, L [A "permanents", L [A "is", A "this"]]] -> True; _ -> False }
    isRight = either (const False) (const True)
    orNone r = case r of { Range (Num 1) (Just b) -> Just (Range (Num 0) (Just b)); Range (Num 0) _ -> Just r; _ -> Nothing }
    plain x = case x of { A _ -> True; L (A f : _) -> f `elem` ["pay-life", "pay-energy"]; _ -> False }
    mine p s = case s of { Act v q t | q == p -> Act v you_ t; _ -> s }
    later v rest = v `elem` concatMap stmtUses rest

stmt_ :: E -> Stmt -> C ([Sx], E)
stmt_ e s = case s of
  Act v p t -> case p of
    Every w k | alone k -> do { q <- players e k; act (put w q e) v q t }
              | not (used e w), not (used e v) -> do { q <- players e k; x <- fst <$> act (put w "q" e) v "q" t; return ([L ["together", L (["for-each", "q", q] ++ x)]], e) }
    _ -> do { q <- players e p; act e v q t }
  Fact v t -> act e v "you" t
  Choose v (App "chance" []) r k -> do
    n <- exactly r
    c <- set e k
    return ([L (["choose-random", nm v, c] ++ n)], e {sets = v : sets e, zones = maybe id (M.insert v) (zoneOfKind k) (zones e)})
  Choose v p r k
    | searching e, App "inZone" [App "libraryOf" [o]] : _ <- [z | z@(App "inZone" _) <- conjuncts k] -> do
        q <- players e p
        unless (o == p) (Left "search of another library")
        n <- case r of { Range a (Just b) | a == b || a == Num 0 -> number e b; _ -> Left "search for any number" }
        c <- cardPreds e [x | x <- conjuncts k, x /= App "inZone" [App "libraryOf" [o]]]
        return ([if c == "any" then L ["search-any", nm v, q, n] else L ["search", nm v, q, "library", c, n]], e {zones = M.insert v "library" (zones e), sets = v : sets e})
    | [App "inZone" [App "libraryOf" _]] <- [z | z@(App "inZone" [App "libraryOf" _]) <- conjuncts k] -> Left "choose from a library"
    | otherwise -> do
        q <- players e p
        c <- set e k
        n <- case r of
          Range (Num 1) (Just (Num 1)) -> return []
          Range a (Just b) | a == b -> (\x -> [":count", x]) <$> number e a
          Range (Num 0) (Just b) -> (\x -> [":up-to", x]) <$> number e b
          Range (Num 0) Nothing -> return [":up-to", L ["count", c]]
          _ -> Left "range of a choice"
        let from = [w | App f [Ref w] <- inner (conjuncts k), f == "among"]
            inner xs = concat [case x of { App "inZone" [y] -> [y]; _ -> [x] } | x <- xs]
            z = case from of { w : _ -> M.lookup w (zones e); _ -> zoneOfKind k }
            hidden = [":hidden" | together e, L (A "cards-in" : _ : A "hand" : _) <- [c]]
        return ([L (["choose", nm v, c, ":by", q] ++ n ++ hidden)], e { zones = maybe id (M.insert v) z (zones e), sets = [v | not (null n)] ++ sets e, taken = foldr (\w -> M.insertWith (++) w [ref e v]) (taken e) from })
  May v p b -> do
    q <- players e p
    x <- block e b
    let m = L (["may", ":by", q] ++ x)
    return (if used e v then ([L ["as", nm v, m]], e {done_ = M.insert v (nm v) (done_ e)}) else ([m], e))
  If v c a b -> do
    unless (not (used e v)) (Left "name of a branch")
    q <- condition e c
    x <- block e a
    y <- block e b
    return ([L (["if", q] ++ x ++ (if null y then [] else ":else" : y))], e)
  EachPlayer v p b
    | alone p -> do { q <- players e p; run (put v q e) b }
    | Just ps <- eachAlone p -> do { xs <- mapM (\q -> players e q >>= \y -> block (put v y e) {together = True} b) ps; return ([L ("together" : concat xs)], e) }
    | otherwise -> do
        q <- object e (Every [-1] p)
        x <- block e {together = True} b
        return ([L ["together", L (["for-each", nm v, q] ++ x)]], e)
  Times n b -> do { m <- number e n; x <- block e b; return ([L (["for-each", "_", m] ++ x)], e) }
  Let t -> do
    n <- number e t
    let k = if ex e == Just "n" then "m" else "n"
    return ([L ["let", k, n]], e {ex = Just k})
  Lasting v _ o [App "staysTappedNext" []] | not (used e v), not (manifold e o) -> do
    x <- object e o
    return ([L ["effect", L [":through-next-untap-of", L ["controller-of", x]], L ["forbid", L ["untaps", "_", L ["is", x], ":untap-step"]]]], e)
  Lasting v w o cs -> do
    unless (not (used e v)) (Left "name of an effect")
    d <- duration e w
    rs <- changes e o cs
    return ([L ("effect" : d : rs)], e)
  Later v (App "done" [Ref u]) ts b | Just d <- M.lookup u (done_ e), not (used e v) -> do
    t <- mapM (target_ e) ts
    x <- block (chosen ts e) b
    return ([L ["if", d, L ("reflexive" : t ++ x)]], e)
  Later v t ts b | not (used e v) -> do
    (ev, life) <- case t of
      App "eachTimeThisTurn" [x] -> return (x, [":this-turn"])
      App "nextTime" [App "thisTurn" [x]] -> return (x, [":once", ":this-turn"])
      App "thisTurn" [x] -> return (x, [":once", ":this-turn"])
      App "atBeginning" [App "stepOf" [App f [], _]] | f `elem` ["theNext", "yourNext"] -> return (t, [":once"])
      App "endOfCombat" [] -> return (t, [":once"])
      _ -> no "later" t
    es <- event e ev
    case es of
      [T p _ [] e'] -> do { g <- mapM (target_ e') ts; x <- block (chosen ts e') {delayed_ = True} b; return ([L (["delayed", p] ++ life ++ g ++ x)], e) }
      _ -> Left "later, one of several"
  Block v b | not (used e v) -> run e b
  -- "when you do", after something that was not a choice: it was done if there is a result
  Block v [Act w p t] | not (used e w) -> do { (x, e') <- stmt_ e (Act v p t); return (x, e' {done_ = M.insert v (L ["exists", ref e v]) (done_ e')}) }
  Block v [c@(Choose w _ _ _), a@(Act _ _ _)] -> do { (x, e') <- run e [c, a]; return (x, e' {done_ = M.insert v (L ["exists", ref e w]) (done_ e')}) }
  _ -> Left ("statement " ++ kindOf s)
  where
    nm v = A (name e v)

-- | A player who is one, not each of several.
alone :: Term -> Bool
alone p = case p of { App f _ -> f `elem` ["controllerOf", "ownerOf", "defendingPlayer", "activePlayer", "you"]; Ref _ -> True; As _ k -> alone k; _ -> False }

-- | "You and that player".
eachAlone :: Term -> Maybe [Term]
eachAlone p = case p of
  App f ps | f `elem` ["or", "both", "and"], all alone ps -> Just ps
  _ -> Nothing

zoneOfKind :: Term -> Maybe Sx
zoneOfKind k = case [z | App "inZone" [App z _] <- conjuncts k] of
  "graveyardOf" : _ -> Just "graveyard"
  "aGraveyard" : _ -> Just "graveyard"
  "handOf" : _ -> Just "hand"
  "exile" : _ -> Just "exile"
  _ -> Nothing

chosen :: [Target] -> E -> E
chosen ts e = e
  { zones = foldr (\(Target v _ k) -> maybe id (M.insert v) (zoneOfKind k)) (zones e) ts
  , sets = [v | Target v r _ <- ts, r /= Range (Num 1) (Just (Num 1))] ++ sets e
  , anyTarget = [v | Target v _ (App "or" k) <- ts, any playerish k] ++ anyTarget e }

target_ :: E -> Target -> C Sx
target_ e (Target v r k) = do
  c <- set e k
  n <- case r of
    Range (Num 1) (Just (Num 1)) -> return []
    Range a (Just b) | a == b -> (\x -> [":count", x]) <$> number e a
    Range (Num 0) (Just b) -> (\x -> [":up-to", x]) <$> number e b
    Range a (Just b) -> (\x y -> [":up-to", y, ":min", x]) <$> number e a <*> number e b
    Range (Num 0) Nothing -> return [":any-number"]
    _ -> Left "range of targets"
  return (L (["target", A (name' v), c] ++ n))
  where name' w = if used e w then name e w else "t"

-- | What a player does, or what happens. The results that can be named are objects and amounts.
act :: E -> Var -> Sx -> Term -> C ([Sx], E)
act e v p t = case t of
  App f (App "both" [a, b] : more) | f `elem` ["destroy", "sacrifice", "move", "tap", "untap", "discard"], not (used e v) -> do
    (x, _) <- act e v p (App f (a : more))
    (y, _) <- act e v p (App f (b : more))
    return ([L ("together" : map bareName (x ++ y))], e)
  -- "the next N damage … this turn": a shield used up the first time it applies (615.8), not one for the whole turn
  App "thisTurn" [App "preventNext" [n, x]] -> do { m <- number e n; preventingWhile (L [":next-time", ":this-turn"]) (hurting x) [":amount", m] }
  App "thisTurn" [App "preventCombatDamage" []] -> plain (L ["effect", ":end-of-turn", L ["prevent", L ["dealt-damage", ":combat"]]])
  App "thisTurn" [App "preventBy" [d, x]] | not (manifold e x) -> do
    y <- object e x
    c <- case d of { App "combatDamage" [] -> return [":combat"]; App "anyDamage" [] -> return []; _ -> no "damage" d }
    preventing (return [[":source", L ["_", L ["is", y]]] ++ c]) []
  App "gainControl" [x] -> object e x >>= \y -> plain (L ["effect", ":forever", L ["affect", y, L ["control", p]]])
  App "revealHand" [] -> plain (L ["reveal", L ["cards-in", p, "hand"]])
  App "revealUntil" [k] -> do
    c <- cardPreds e (conjuncts k)
    let seen = A (name e v ++ "all")
    unless (used e v) (Left "cards nobody uses")
    return ([L ["let", seen, L ["library-until", p, c]], L ["reveal", seen], L ["let", nm, L ["objects", "library", conj [L ["is", seen], c]]]]
      , e {zones = M.insert v "library" (zones e), sets = v : sets e, whole = M.insert v seen (whole e), taken = M.insert v [nm] (taken e)})
  -- `(investigate)` is always yours: another player's Clue is written out, under them (701.16a)
  App "act0" [App "investigate" []] | p /= "you" -> plain (L ["create-tokens", "1", clue, ":under", p])
  App "act0" [App f []] | Just x <- lookup f [("proliferate", L ["proliferate", p]), ("populate", "(populate)"), ("investigate", "(investigate)"), ("manifest_dread", "(manifest-dread)")] -> plain x
  App "act0" [x] -> no "keyword action" x
  App "actN" [App f [], n] | f `elem` ["discover", "adapt", "monstrosity", "bolster", "mobilize"], p == "you" -> number e n >>= \x -> plain (L [A f, x])
                           | f == "incubate" -> number e n >>= \x -> plain (L ["incubate", p, x])
  App "amass" [k, n] -> do { x <- number e n; w <- case k of { App s [] -> return (lower s); _ -> no "amass" k }; plain (L ["amass", p, w, x]) }
  App "createAttacking" (n : k : gs) -> making n k gs [":tapped", ":attacking"]
  App "draw" [n] -> do { x <- number e n; objects_ (L ["draw", p, x]) (Just "hand") }
  App "gainLife" [n] -> number e n >>= \x -> amount_ (L ["gain-life", p, x])
  App "loseLife" [n] -> number e n >>= \x -> amount_ (L ["lose-life", p, x])
  App "deal" [s, n, o] -> do { a <- object e s; x <- number e n; damage a x o }
  App "destroy" [x] -> moving e x >>= \y -> lost x (L ["destroy", y])
  App "destroy" [x, App "cantBeRegenerated" []] -> object e x >>= \y -> lost x (L ["destroy", y, ":no-regenerate"])
  -- later it may be another player's, who isn't told to sacrifice it (701.21a)
  App "sacrifice" [x] | delayed_ e, p == "you", not (used e v) -> object e x >>= \y -> lost x (L ["sacrifice", L ["permanents", conj [L ["is", y], L ["controlled-by", p]]]])
  App "sacrifice" [x] -> object e x >>= \y -> lost x (L ["sacrifice", y])
  App "discard" [x] -> object e x >>= \y -> objects_ (L ["discard", y]) (Just "graveyard")
  App "discardHand" [] -> objects_ (L ["discard", L ["cards-in", p, "hand"]]) (Just "graveyard")
  App "move" (x : to : _) -> move x to
  App "exileUntilLeaves" [x] -> moving e x >>= \y -> objects_ (L ["exile-until", y]) (Just "exile")
  App "putOn" [Some _ r (App "counters" [k]), x] | Range a (Just b) <- r, a == b -> do { c <- counter k; n <- number e a; y <- object e x; objects_ (L (["put-counters", y, c, n] ++ [z | p /= "you", z <- [":by", p]])) Nothing }
  App "remove" [Some _ r (App "counters" [k]), x] | Range a (Just b) <- r, a == b -> do { c <- counter k; n <- number e a; y <- object e x; plain (L ["remove-counters", y, c, n]) }
  App "getEnergy" [n] -> energy n >>= \x -> plain (L ["put-counters", p, "energy", x])
  App "addMana" [m] -> made m >>= \xs -> (if used e v then Left "name of mana" else return (xs, e))
  App "create" (n : k : gs) -> making n k gs []
  App "createCopy" [n, o] -> do { x <- number e n; y <- object e o; objects_ (L (["create-token-copy", y] ++ [z | x /= "1", z <- [":count", x]])) Nothing }
  App "shuffle" [] -> plain (L ["shuffle", p])
  App "searchLibrary" [] -> if used e v then Left "name of a search" else return ([], e {searching = True})
  App "reveal" [x] -> object e x >>= \y -> objects_ (L ["reveal", y]) (zoneOf x)
  App "tap" [x] -> object e x >>= \y -> objects_ (L ["tap", y]) Nothing
  App "untap" [x] -> object e x >>= \y -> objects_ (L ["untap", y]) Nothing
  App "counterSpell" [x] -> object e x >>= \y -> plain (L ["counter", y])
  App "regenerate" [x] -> object e x >>= \y -> plain (L ["regenerate", y])
  App "transform" [x] -> object e x >>= \y -> plain (L ["transform", y])
  App "attach" [a, b] | manifold e a, not (manifold e b) -> (\x y -> L ["for-each", "o", x, L ["attach", "o", y]]) <$> object e a <*> object e b >>= plain
  App "attach" [a, b] | manifold e b -> (\x y -> L ["for-each", "o", y, L ["attach", x, "o"]]) <$> object e a <*> object e b >>= plain
  App "attach" [a, b] -> (\x y -> L ["attach", x, y]) <$> object e a <*> object e b >>= plain
  App "fights" [a, b] | manifold e b, not (manifold e a) -> (\x y -> L ["for-each", "o", y, L ["fight", x, "o"]]) <$> object e a <*> object e b >>= plain
  App "fights" [a, b] -> (\x y -> L ["fight", x, y]) <$> object e a <*> object e b >>= plain
  App "actN" [App f [], n] | f `elem` ["scry", "surveil"] -> number e n >>= \x -> plain (L [A f, p, x])
  App "mill" [n] -> number e n >>= \x -> objects_ (L ["mill", p, x]) (Just "graveyard")
  App "investigate" [] | p == "you" -> plain "(investigate)"
  App "proliferate" [] -> plain (L ["proliferate", p])
  App "lookAtTop" [n, o] -> do { x <- number e n; q <- players e o; top [L ["look-at", p, nm]] q x }
  App "revealTop" [n, o] -> do { x <- number e n; q <- players e o; top [L ["reveal", nm]] q x }
  App "exileTop" [n, o] -> do { x <- number e n; q <- players e o; objects_ (L [exiling, L ["top-of-library", q, x]]) (Just "exile") }
  App "copy" [x] -> object e x >>= \y -> objects_ (L (["copy-spell", y] ++ [z | p /= "you", z <- [":by", p]])) Nothing
  App "newTargets" [x] -> object e x >>= \y -> plain (L ["choose-new-targets", y])
  App "entersTapped" [App "this" []] | entering_ e -> plain "(enter-tapped)"
  App "payLife" [n] -> number e n >>= \x -> plain (L ["pay", L ["cost", L ["pay-life", x]], ":by", p])
  _ -> no "action" t
  where
    nm = A (name e v)
    plain x | used e v = Left "name of a result"
            | otherwise = return ([x], e)
    objects_ x z | used e v = return ([L ["as", nm, x]], e {zones = maybe id (M.insert v) z (zones e), sets = v : sets e})
                 | otherwise = return ([x], e)
    bareName x = case x of { L [A "as", _, y] -> y; _ -> x }
    exiling = if isJust (linked e) then "exile-linked" else "exile" :: Sx
    -- After a move the name means what the object became (400.7). "Its power" still looks at what it was, so what
    -- died or was sacrificed keeps its old name for everything but another move.
    moved x s z = renamed x s z (\w n e' -> (put w n e') {gone = M.delete w (gone e')}) (\n e' -> (put [] n e') {goneThis = Nothing})
    lost x s = renamed x s "graveyard" (\w n e' -> e' {gone = M.insert w n (gone e')}) (\n e' -> e' {goneThis = Just n})
    renamed x s z one_ this_ = case x of
      _ | used e v -> (\(y, e') -> (y, follow nm e')) <$> objects_ s (Just z)
      Ref w -> let n = again w (A (name e w)) in return ([L ["as", n, s]], follow n e)
      App "this" [] -> let n = again [] "v0" in return ([L ["as", n, s]], follow n e)
      _ -> return ([s], e)
      where again w first_ = case (M.lookup w (sub e), first_) of
              (Just (A o), _) | take 1 o == "v" -> A (o ++ "new")
              (_, A o) -> A (o ++ "new")
              _ -> first_
            follow n e' = case x of
              Ref w -> let e'' = one_ w n e' in e'' {zones = M.insert w z (zones e''), sets = if M.lookup w (sub e'') == Just n then w : sets e'' else sets e''}
              App "this" [] -> this_ n e'
              _ -> e'
    hurting x = do
      y <- object e x
      return (case x of
        Ref w | w `elem` anyTarget e -> [[":to-object", L ["_", L ["is", y]]], [":to-player", L ["_", y]]]
        App "you" [] -> [[":to-player", L ["_", "you"]]]
        _ -> [[":to-object", L ["_", L ["is", y]]]])
    preventing = preventingWhile ":end-of-turn"
    preventingWhile d slots more = do { ss <- slots; plain (L (["effect", d] ++ [L (["prevent", L ("dealt-damage" : s)] ++ more) | s <- ss])) }
    making n k gs flags = do
      x <- number e n
      extra <- concat <$> mapM abilities gs
      y <- create x k extra flags
      objects_ y (Just "battlefield")
    amount_ x | used e v = return ([L ["as", nm, x]], e {amounts = v : amounts e})
              | otherwise = return ([x], e)
    zoneOf x = case x of { Ref w -> M.lookup w (zones e); _ -> Nothing }
    top more q x = do
      unless (used e v) (Left "cards nobody uses")
      return (L ["let", nm, L ["top-of-library", q, x]] : more, e {zones = M.insert v "library" (zones e), sets = v : sets e})
    -- damage to each of several is dealt at the same time
    damage a x o = case o of
      App "both" [c, d] | not (used e v) -> do { (y, _) <- damage a x c; (z, _) <- damage a x d; return ([L ("together" : concatMap bare (y ++ z))], e) }
      Every w k -> do { c <- set e k; let { q = A (if used e w then name e w else "o") }; if used e v then Left "amount of several" else return ([L ["together", L ["for-each", q, c, L ["damage", a, x, q]]]], e) }
      _ | manifold e o, not (used e v) -> object e o >>= \y -> return ([L ["together", L ["for-each", "o", y, L ["damage", a, x, "o"]]]], e)
      _ -> object e o >>= \y -> amount_ (L ["damage", a, x, y])
    bare x = case x of { L ("together" : ys) -> ys; _ -> [x] }
    move x to = case (x, to) of
      (App "theRest" [r], _) -> rest r to
      (_, App "handOf" _) -> go [":to", "hand"] "hand"
      (_, App "exile" []) -> moving e x >>= \y -> moved x (L [exiling, y]) "exile"
      (_, App "libraryOf" _) -> go [":to", "library"] "library"
      (_, App "graveyardOf" _) -> go [":to", "graveyard"] "graveyard"
      (_, App "battlefield" []) -> go ([":to", "battlefield"] ++ control) "battlefield"
      (_, App "under" [o]) -> under o >>= \u -> go ([":to", "battlefield"] ++ u) "battlefield"
      (_, App "entering" [w]) -> enteringAs w >>= \u -> go ([":to", "battlefield"] ++ u ++ control) "battlefield"
      (_, App "enteringUnder" [w, o]) -> do { u <- enteringAs w; c <- under o; go ([":to", "battlefield"] ++ u ++ c) "battlefield" }
      -- several cards put there are put in an order of the owner's choice
      -- one card goes on top without :position, as the engine's cards write it (MEASURED, 2026-12-14: with it, 10 work
      -- cards differ from theirs and 1 is the same)
      (_, App "topOf" _) -> go ([":to", "library"] ++ (if manifold e x then [":position", "top"] else [])) "library"
      (_, App "bottomOf" _) -> go [":to", "library", ":position", "bottom"] "library"
      _ -> no "destination" to
      where go ws z = moving e x >>= \y -> moved x (L (["move", y] ++ ws)) z
    control = if p == "you" then [] else [":under", p]
    under o = case o of
      App "ownerOf" _ -> return [":under", "owner"]
      _ -> (\q -> [":under", q]) <$> players e o
    enteringAs w = case w of
      App "tappedIn" [] -> return [":tapped"]
      App "attackingIn" [] -> return [":attacking"]
      App "tappedAttackingIn" [] -> return [":tapped", ":attacking"]
      App "attachedIn" [x] -> (\y -> [":attached-to", y]) <$> object e x
      App "transformedIn" [] -> return [":transformed"]
      App "countersIn" [Some _ r (App "counters" [k])] | Range a (Just b) <- r, a == b -> (\c n -> [":with-counters", c, n]) <$> counter k <*> number e a
      _ -> no "entering" w
    -- what is left of the cards that were looked at
    rest r to = do
      w <- case r of { Ref u -> return u; App "among" [Ref u] -> return u; _ -> no "rest of" r }
      z <- if M.member w (whole e) then return "library" else maybe (Left "rest in an unknown zone") return (M.lookup w (zones e))
      let left_ = L ["objects", z, conj (L ["is", fromMaybe (ref e w) (M.lookup w (whole e))] : [neg (L ["is", c]) | c <- fromMaybe [] (M.lookup w (taken e))])]
      case to of
        App "bottomRandom" _ -> plains [L ["let", "rest", left_], L ["choose-random", "order", "rest", ":count", L ["count", "rest"]], L ["move", "order", ":to", "library", ":position", "bottom"]]
        App "bottomAnyOrder" _ -> plains [L ["let", "rest", left_], L ["choose", "order", "rest", ":by", p, ":count", L ["count", "rest"], ":in-order"], L ["move", "order", ":to", "library", ":position", "bottom"]]
        App "graveyardOf" _ -> plains [L ["move", left_, ":to", "graveyard"]]
        App "handOf" _ -> plains [L ["move", left_, ":to", "hand"]]
        App "bottomOf" _ -> plains [L ["move", left_, ":to", "library", ":position", "bottom"]]
        App "exile" [] -> plains [L ["exile", left_]]
        _ -> no "destination" to
    plains xs = if used e v then Left "name of a result" else return (xs, e)
    made m = case m of
      App s [] | take 1 s == "{" -> mana m >>= \x -> return [add x []]
      App "eitherMana" [a, b] -> (\x y -> [add (L ["one-of", x, y]) []]) <$> letter a <*> letter b
      App "threeMana" [a, b, c] -> (\x y z -> [add (L ["one-of", x, y, z]) []]) <$> letter a <*> letter b <*> letter c
      App "anyColor" [Num 1] -> return [add five []]
      App "anyColor" [n] -> (\x -> [L ["for-each", "_", x, add five []]]) <$> number e n
      App "anyOneColor" [n] -> (\x -> [add five [":times", x]]) <$> number e n
      App "times" [a@(App s []), n] | take 1 s == "{" -> (\x k -> [add x [":times", k]]) <$> mana a <*> number e n
      App "times" [a, n] -> (\xs k -> [L (["for-each", "_", k] ++ xs)]) <$> made a <*> number e n
      _ -> no "mana" m
    add m more = L (["add-mana", p, m] ++ more ++ maybe [] (\o -> [":only", o]) (only_ e))
    five = L ["one-of", "W", "U", "B", "R", "G"]
    letter x = case x of { App ['{', c, '}'] [] -> return (A [c]); _ -> no "mana" x }
    create n k extra flags = case k of
      App "and" ws | Just f <- predefined ws, p == "you", null extra, null flags -> return (L [A f, n])
      App "tokenSizedTapped" xs -> create n (App "tokenSized" xs) extra (":tapped" : flags)
      App "tokenWith" (App "tokenSizedTapped" xs : gs) -> create n (App "tokenWith" (App "tokenSized" xs : gs)) extra (":tapped" : flags)
      _ -> (\y -> L (["create-tokens", n, y] ++ control ++ flags)) <$> token k extra
    predefined ws = case [w | App w [] <- ws, w /= "token"] of
      [w] -> lookup w [("Treasure", "create-treasures"), ("Food", "create-food"), ("Clue", "create-clues"), ("Blood", "create-blood"), ("Junk", "create-junk"), ("Mutagen", "create-mutagens")]
      _ -> Nothing
    token k extra = do
      (ws, size_, gs') <- described k
      let gs = gs' ++ extra
      let names_ = [w | App w [] <- ws, w /= "token"]
          ts = order [w | w <- names_, w `elem` typeWords]
          cs = [w | w <- names_, w `elem` colorWords]
          ss = [w | w <- names_, isUpper (head w), w `notElem` typeWords, w `notElem` superWords]
          supers = [w | w <- names_, w `elem` superWords]
      unless (length ws == length [() | App _ [] <- ws] && all (\w -> isUpper (head w) || w `elem` "colorless" : colorWords) names_) (Left "token description")
      when (null ss) (Left "token without a name")
      return (L (["token", quote (unwords (map (map (\c -> if c == '_' then ' ' else c)) ss))]
        ++ [L ("supertypes" : map lower supers) | not (null supers)] ++ [L ("types" : map lower ts), L ("subtypes" : map lower ss)]
        ++ [L ("colors" : map A cs) | not (null cs)] ++ size_ ++ gs))
    order ts = [t' | t' <- ["Artifact", "Enchantment", "Land", "Creature"], t' `elem` ts] ++ [t' | t' <- ts, t' `notElem` ["Artifact", "Enchantment", "Land", "Creature"]]
    described k = case k of
      App "tokenSized" [App "size" [Num a, Num b], w] -> return (concatMap colours (conjuncts w), [L ["pt", A (show a), A (show b)]], [])
      App "tokenWith" [w, g] -> do { (ws, sz, gs) <- described w; xs <- abilities g; return (ws, sz, gs ++ xs) }
      App "tokenWith" (w : g : more) -> do { (ws, sz, gs) <- described w; xs <- concat <$> mapM abilities (g : more); return (ws, sz, gs ++ xs) }
      _ -> no "token" k
    colours w = case w of { App "andColor" [a, b] -> [a, b]; _ -> [w] }
    abilities g = case g of
      App "and" xs -> concat <$> mapM abilities xs
      Ability a -> ability_ e a
      _ -> (: []) <$> keyword e g

-- Abilities ----------------------------------------------------------------------------------------------------

ability_ :: E -> Ability -> C [Sx]
ability_ e a = case form a of
  Keyword k -> do { need (null (gate a) && null (limits a) && null (body a)); (: []) <$> keyword e k }
  Spell -> do
    need (null (gate a) && null (limits a))
    b <- effects e
    return [L ("spell" : b)]
  Triggered t -> do
    es <- event e t
    mapM (\(T p _ os e') -> do { g <- gated e'; l <- mapM triggerLimit (limits a); b <- effects e'; return (L (["triggered", p] ++ concat l ++ os ++ [x | null os, whence (body a), x <- [":zone", "graveyard"]] ++ g ++ b)) }) es
  Activated c | (App "spendOnlyOn" [Some v _ k] : _, rest) <- partition ((== "spendOnlyOn") . headOf) (limits a), not (used e v) -> do
    p <- preds e (conjuncts k)
    need (only_ e == Nothing && "addMana" `elem` map kindOf (body a))
    ability_ e {only_ = Just (conj ["spell", p])} a {limits = rest}
  Activated c -> do
    (l, conds) <- foldM activeLimit ([], []) (limits a)
    g <- gates e (map Right (gate a) ++ map Left conds)
    case c of
      [Act _ _ (App f [n])] | f `elem` ["loyaltyUp", "loyaltyDown"] -> do
        need (null l && null g)
        x <- number e n
        b <- effects e
        case x of
          A k -> return [L (["loyalty-ability", A ((if f == "loyaltyUp" then "+" else "-") ++ k)] ++ b)]
          _ -> Left "loyalty cost"
      _ -> do
        (xs, z, e') <- cost e c
        b <- effects e'
        let zone_ = if isJust z then z else if whence (body a) then Just "graveyard" else Nothing
        return [L (["activated", L ("cost" : xs)] ++ l ++ maybe [] (\y -> [":zone", y]) zone_ ++ g ++ b)]
  Static -> do
    need (null (limits a) && null (targets a) && modes a == Nothing)
    g <- mapM (condition e) (gate a)
    -- "x" in a static ability is always the current value
    (e', b) <- case body a of { Let t : rest -> do { n <- number e t; return (e {ex = Just n}, rest) }; b -> return (e, b) }
    concat <$> mapM (static e' g) b
  AsEnters -> do
    need (null (gate a) && null (limits a) && null (targets a))
    b <- block e {entering_ = True} (body a)
    return [L ["static", L ["replace", L ["enters", "_", L ["is", "this"]], L ("as-enters" : b)]]]
  Chapter c -> do
    need (null (gate a) && null (limits a))
    ks <- mapM roman (splitOn (filter (/= ' ') c))
    b <- effects e
    return [L ("chapter" : ks ++ b)]
  AdditionalCost -> Left "additional cost"
  AlternativeCost -> Left "alternative cost"
  Unread s _ _ -> Left ("unread at " ++ s)
  where
    need ok = unless ok (Left "limits on an ability")
    -- an ability that moves its own card out of the graveyard works there (113.6m)
    whence = any fromGraveyard
    fromGraveyard s = case s of
      Act _ _ (App "move" [App "this" [], _, App "from" [App "graveyardOf" [App "you" []]]]) -> True
      Block _ b -> whence b
      May _ _ b -> whence b
      If _ _ x y -> whence (x ++ y)
      _ -> False
    effects given_ = do
      let e' = given_ {resolving = True}
      t <- mapM (target_ e') (targets a)
      let e'' = chosen (targets a) e'
      (b, after) <- run e'' (body a)
      m <- maybe (return []) (choice after) (modes a)
      when (null t && null b && null m) (Left "empty ability")
      return (t ++ b ++ m)
    choice e' (r, ms) = do
      n <- case r of
        Range (Num 1) (Just (Num 1)) -> return []
        Range (Num x) (Just (Num y)) | x == y -> return [":count", A (show x)]
        Range (Num 0) (Just (Num y)) -> return [":up-to", A (show y)]
        Range (Num 1) Nothing -> return [":one-or-more"]
        Range (Num 1) (Just (Num 2)) | length ms == 2 -> return [":one-or-more"]
        _ -> Left "number of modes"
      xs <- mapM (\(ts, b) -> do { t <- mapM (target_ e') ts; y <- block (chosen ts e') b; return (L ("mode" : t ++ y)) }) ms
      return [L ("choose-one" : n ++ xs)]
    gated e' = gates e' (map Right (gate a))
    gates _ [] = return []
    gates e' cs = do { xs <- mapM (condition e' . either id id) cs; return [":if", case xs of { [x] -> x; _ -> L ("and" : xs) }] }
    triggerLimit l = case l of
      App "triggersOnceEachTurn" [] -> return [":once-each-turn"]
      _ -> no "limit" l
    activeLimit (l, cs) x = case x of
      App "activate" [App "asSorcery" []] -> return (l ++ [":sorcery"], cs)
      App "activate" [App "onceEachTurn" []] -> return (l ++ [":once-each-turn"], cs)
      App "activate" [App "inYourTurn" []] -> return (l ++ [":your-turn"], cs)
      App "activate" [App "whenTrue" [c]] -> return (l, cs ++ [c])
      App "activate" [App "and" ys] -> foldM activeLimit (l, cs) [App "activate" [y] | y <- ys]
      App "rule" [App "exhaust" []] -> return (l ++ [":exhaust"], cs)
      App "rule" [App "power-up" []] -> return (l ++ [":power-up"], cs)
      _ -> no "limit" x

roman :: String -> C Sx
roman s = maybe (Left "chapter number") (return . A . show) (lookup s (zip ["I", "II", "III", "IV", "V", "VI"] [1 :: Int ..]))

splitOn :: String -> [String]
splitOn s = case break (== ',') s of { (a, _ : b) -> a : splitOn b; (a, []) -> [a] }

-- | One statement of a static ability, and the conditions it stands under.
static :: E -> [Sx] -> Stmt -> C [Sx]
static e g s = case s of
  -- "costs less if it targets ...": what is targeted belongs to the description of the spell
  If v (App "targetsThat" [App "this" [], Some w _ k]) [Lasting u (App "always" []) (App "this" []) [App "costsLess" [m]]] [] | not (any (used e) [v, w, u]), null g, not (playerish k) -> do
    p <- preds e (conjuncts k)
    xs <- changes e (App "this" []) [App "costsLess" [m]]
    return [L ["static", ":zone", "stack", L ["cost-reduction", conj [L ["is", "this"], L ["targets", p]], n]] | L [_, _, n] <- xs]
  If v c a b | not (used e v) -> do
    q <- condition e c
    x <- concat <$> mapM (static e (g ++ [q])) a
    y <- concat <$> mapM (static e (g ++ [neg q])) b
    return (x ++ y)
  Lasting v w o cs | not (used e v) -> do
    q <- case w of { App "always" [] -> return []; App "while" [c] -> (: []) <$> condition e c; _ -> no "duration" w }
    rs <- changes e o cs
    let onStack = o == App "this" [] && any ((`elem` ["costsLess", "costsMore", "costsLessForEach", "cantBeCountered"]) . headOf) cs
    return [L (["static"] ++ [x | onStack, x <- [":zone", "stack"]] ++ iff (g ++ q) ++ rs)]
  Fact v t | not (used e v) -> fact t
  Act v (App "you" []) t | not (used e v) -> fact t
  Block v b | not (used e v) -> concat <$> mapM (static e g) b
  May v (App "you" []) [Act _ (App "you" []) t] | not (used e v) -> case t of
    App "castAsFlash" [Every _ k] -> (\p -> [L (["static"] ++ iff g ++ [L ["affect", "you", L ["flash-for", p]]])]) <$> preds e (conjuncts k)
    App "play" [Every _ (App "Land" []), App "from" [App "graveyardOf" [App "you" []]]] -> return [L (["static"] ++ iff g ++ [L ["affect", L ["cards-in", "you", "graveyard"], L ["may-play", ":lands"]]])]
    _ -> no "static may" t
  _ -> Left ("static " ++ kindOf s)
  where
    iff cs = case cs of { [] -> []; [c] -> [":if", c]; _ -> [":if", L ("and" : cs)] }
    entering x change = do
      p <- case x of
        App "this" [] -> return [L ["is", "this"]]
        Every w k | not (used e w) -> (\q -> [q | q /= "any"]) <$> preds e (conjuncts k)
        _ -> no "entering" x
      return [L ["static", L (["replace", L (["enters", "_"] ++ p)] ++ iff g ++ [L ["modify", change]])]]
    fact t = case t of
      App "entersTapped" [x] -> entering x "tapped"
      App "entersWith" [x, Some _ r (App "counters" [k])] | Range a (Just b) <- r, a == b -> do { c <- counter k; n <- number e a; entering x (L ["with-counters", c, n]) }
      App "entersWithEach" [x, Some _ r (App "counters" [k]), m] | Range a (Just b) <- r, a == b -> do
        c <- counter k
        n <- number e m
        q <- if a == Num 1 then return n else (\y -> L ["*", y, n]) <$> number e a
        entering x (L ["with-counters", c, q])
      App "controlsIt" [p, x] -> (\q o -> [L (["static"] ++ iff g ++ [L ["affect", o, L ["control", q]]])]) <$> players e p <*> object e x
      App "powerEqual" [App "this" [], n] | (_, y) <- printed e, number_ y -> (\m -> [L (["static"] ++ iff g ++ [L ["affect", "this", L ["cda-pt", m, A y]]])]) <$> number e n
      App "toughnessEqual" [App "this" [], n] | (y, _) <- printed e, number_ y -> (\m -> [L (["static"] ++ iff g ++ [L ["affect", "this", L ["cda-pt", A y, m]]])]) <$> number e n
      App "pTEqual" [x, n] -> do { o <- object e x; m <- number e n; return [L (["static"] ++ iff g ++ [L ["affect", o, L ["cda-pt", m, m]]])] }
      _ -> no "static" t
