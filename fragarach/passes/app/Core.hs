-- | The core language: a card as a small program. It differs from the parsed tree in six ways.
--   * Targets are declared once, at the head of an ability.
--   * Whatever is referred to has a name. "It", "that creature", "that much" are gone.
--   * A choice is a statement of its own, and says who chooses, how many and from what.
--   * "If you do", "otherwise", "instead" and "unless they pay" are branches.
--   * "Where x is" comes before the first use of x.
--   * How long something lasts, and when it happens, is stated.
-- There is no recursion, no loop without a bound and no definition: a program is a finite tree.
module Core where

import Data.List (intercalate, nub)
import qualified Data.Map.Strict as M
import Tree (Path)

-- | A name for something said: the place of the phrase that introduced it.
type Var = Path

-- | Predicates, objects, players, values, events. The heads are those of the grammar, after removing wording.
data Term
  = App String [Term]
  | Num Int
  | Ref Var
  | Some Var Range Term          -- there is something like this (in a trigger or a condition)
  | Every Var Term               -- each thing like this
  | As Var Term                  -- name a term
  | Ability Ability              -- a granted ability
  deriving (Eq, Show)

-- | At least, at most. Nothing: no upper bound.
data Range = Range Term (Maybe Term) deriving (Eq, Show)

data Target = Target Var Range Term deriving (Eq, Show)

data Form
  = Spell | Static | Triggered Term | Activated [Stmt] | Keyword Term
  | AsEnters | AdditionalCost | AlternativeCost | Chapter String
  | Unread String [String] String       -- an ability that could not be read (docs/theory.md, layer 4): the stage that
                                        -- refused it (parse, reference, compile, type), why, and its text. Never made by
                                        -- Elab: `ir read` makes it, so that every card has an IR
  deriving (Eq, Show)

data Ability_ a = Ability_
  { form :: Form, gate :: [Term], limits :: [Term], targets :: [Target], body :: [Stmt], modes :: Maybe (Range, [a]) }
  deriving (Eq, Show)

type Mode = ([Target], [Stmt])
type Ability = Ability_ Mode

data Stmt
  = Act Var Term Term                   -- this player does this (its name stands for the doing and its result)
  | Fact Var Term                       -- something happens or holds, with no player acting
  | Choose Var Term Range Term          -- this player chooses this many of these
  | May Var Term [Stmt]                 -- this player may do all this
  | If Var Term [Stmt] [Stmt]
  | EachPlayer Var Term [Stmt]          -- they choose in turn order, then do it at the same time (101.4)
  | Times Term [Stmt]
  | Lasting Var Term Term [Term]        -- how long, what, which changes
  | Later Var Term [Target] [Stmt]      -- when that happens; its targets are chosen then
  | Replace Var Term [Stmt]             -- when that would happen, this instead
  | Let Term                            -- the value of x from here on
  | Block Var [Stmt]
  deriving (Eq, Show)

-- Names that are defined and names that are used ------------------------------------------------------------

termDefs, termUses :: Term -> [Var]
termDefs t = case t of
  App _ xs -> concatMap termDefs xs
  Some v r p -> v : rangeOf termDefs r ++ termDefs p
  Every v p -> v : termDefs p
  As v p -> v : termDefs p
  Ability a -> abilityDefs a
  _ -> []
termUses t = case t of
  App _ xs -> concatMap termUses xs
  Ref v -> [v]
  Some _ r p -> rangeOf termUses r ++ termUses p
  Every _ p -> termUses p
  As _ p -> termUses p
  Ability a -> abilityUses a
  _ -> []

rangeOf :: (Term -> [Var]) -> Range -> [Var]
rangeOf f (Range a b) = f a ++ maybe [] f b

stmtDefs, stmtUses :: Stmt -> [Var]
stmtDefs = walk (\v -> [v]) termDefs
stmtUses = walk (const []) termUses

walk :: (Var -> [Var]) -> (Term -> [Var]) -> Stmt -> [Var]
walk d f s = case s of
  Act v p a -> d v ++ f p ++ f a
  Fact v a -> d v ++ f a
  Choose v p r k -> d v ++ f p ++ rangeOf f r ++ f k
  May v p b -> d v ++ f p ++ go b
  If v c a b -> d v ++ f c ++ go a ++ go b
  EachPlayer v p b -> d v ++ f p ++ go b
  Times n b -> f n ++ go b
  Lasting v w o cs -> d v ++ f w ++ f o ++ concatMap f cs
  Later v e ts b -> d v ++ f e ++ concat [d w ++ rangeOf f r ++ f k | Target w r k <- ts] ++ go b
  Replace v e b -> d v ++ f e ++ go b
  Let x -> f x
  Block v b -> d v ++ go b
  where go = concatMap (walk d f)

-- | The statement with @f@ applied to each of its terms, in nested statements too (not inside a term: @f@ does that).
mapTerms :: (Term -> Term) -> Stmt -> Stmt
mapTerms f s = case s of
  Act v p a -> Act v (f p) (f a)
  Fact v a -> Fact v (f a)
  Choose v p r k -> Choose v (f p) (onRange r) (f k)
  May v p b -> May v (f p) (go b)
  If v c a b -> If v (f c) (go a) (go b)
  EachPlayer v p b -> EachPlayer v (f p) (go b)
  Times n b -> Times (f n) (go b)
  Lasting v w o cs -> Lasting v (f w) (f o) (map f cs)
  Later v e ts b -> Later v (f e) [Target w (onRange r) (f k) | Target w r k <- ts] (go b)
  Replace v e b -> Replace v (f e) (go b)
  Let x -> Let (f x)
  Block v b -> Block v (go b)
  where
    go = map (mapTerms f)
    onRange (Range a b) = Range (f a) (f <$> b)

-- | The statement with @f@ applied to it and to every statement nested in it, the innermost first.
mapStmts :: (Stmt -> Stmt) -> Stmt -> Stmt
mapStmts f s = f (case s of
  May v p b -> May v p (go b)
  If v c a b -> If v c (go a) (go b)
  EachPlayer v p b -> EachPlayer v p (go b)
  Times n b -> Times n (go b)
  Later v e ts b -> Later v e ts (go b)
  Replace v e b -> Replace v e (go b)
  Block v b -> Block v (go b)
  _ -> s)
  where go = map (mapStmts f)

-- | The terms of a statement, in nested statements too, in order.
stmtTerms :: Stmt -> [Term]
stmtTerms s = case s of
  Act _ p a -> [p, a]
  Fact _ a -> [a]
  Choose _ p (Range a b) k -> [p, a] ++ maybe [] pure b ++ [k]
  May _ p b -> p : go b
  If _ c a b -> c : go a ++ go b
  EachPlayer _ p b -> p : go b
  Times n b -> n : go b
  Lasting _ w o cs -> w : o : cs
  Later _ e ts b -> e : concat [a : maybe [] pure c ++ [k] | Target _ (Range a c) k <- ts] ++ go b
  Replace _ e b -> e : go b
  Let x -> [x]
  Block _ b -> go b
  where go = concatMap stmtTerms

-- | Every occurrence of @a@ in a term made @b@; granted abilities are not entered (their names are their own).
replace :: Term -> Term -> Term -> Term
replace a b t
  | t == a = b
  | otherwise = case t of
      App h xs -> App h (map (replace a b) xs)
      Some v (Range x y) p -> Some v (Range (replace a b x) (replace a b <$> y)) (replace a b p)
      Every v p -> Every v (replace a b p)
      As v p -> As v (replace a b p)
      _ -> t

-- | The subterms of a term, the term first; granted abilities are not entered.
subterms :: Term -> [Term]
subterms t = t : case t of
  App _ xs -> concatMap subterms xs
  Some _ (Range x y) p -> subterms x ++ maybe [] subterms y ++ subterms p
  Every _ p -> subterms p
  As _ p -> subterms p
  _ -> []

formWith :: (Stmt -> [Var]) -> (Term -> [Var]) -> Form -> [Var]
formWith g f x = case x of { Triggered t -> f t; Activated c -> concatMap g c; Keyword t -> f t; _ -> [] }

abilityDefs, abilityUses :: Ability -> [Var]
abilityDefs a = [v | Target v _ _ <- allTargets a] ++ overAbility stmtDefs termDefs a
abilityUses = overAbility stmtUses termUses

allTargets :: Ability -> [Target]
allTargets a = targets a ++ maybe [] (concatMap fst . snd) (modes a)

overAbility :: (Stmt -> [Var]) -> (Term -> [Var]) -> Ability -> [Var]
overAbility g f a = formWith g f (form a) ++ concatMap f (gate a ++ limits a) ++ concat [rangeOf f r ++ f k | Target _ r k <- allTargets a]
  ++ concatMap g (body a ++ maybe [] (concatMap snd . snd) (modes a))

-- | The label of a statement, if others can refer to it.
label :: Stmt -> Maybe Var
label s = case s of
  Act v _ _ -> Just v
  Fact v _ -> Just v
  Choose v _ _ _ -> Just v
  May v _ _ -> Just v
  If v _ _ _ -> Just v
  EachPlayer v _ _ -> Just v
  Lasting v _ _ _ -> Just v
  Later v _ _ _ -> Just v
  Replace v _ _ -> Just v
  Block v _ -> Just v
  _ -> Nothing

-- | Names used where they are not in scope. A name is in scope after its definition. What is defined in a branch, a
-- later event or a replacement stays in there. What is defined under "may" or "each player" can be used after it and
-- then means what there is of it. Other abilities of the card are visible (linked abilities).
outOfScope :: [Ability] -> [Var]
outOfScope = nub . concat . outOfScopeEach

-- | For each ability of a face, the names it uses that are defined nowhere it can see.
outOfScopeEach :: [Ability] -> [[Var]]
outOfScopeEach as = [go (concat [abilityDefs b | (m, b) <- zip [0 :: Int ..] as, m /= n]) a | (n, a) <- zip [0 ..] as]
  where
    go out a = concatMap (missing inForm) terms ++ snd (block known (body a)) ++ concat [snd (block (known ++ [v | Target v _ _ <- ts]) b) | Just (_, ms) <- [modes a], (ts, b) <- ms]
      where
        (inForm, costs) = case form a of { Activated c -> block out c; f -> (formWith (const []) termDefs f ++ out, []) }
        inGate = concatMap termDefs (gate a ++ limits a) ++ inForm
        known = [v | Target v _ _ <- targets a] ++ concat [rangeOf termDefs r ++ termDefs k | Target _ r k <- targets a] ++ inGate
        terms = gate a ++ [k | Target _ _ k <- targets a] ++ [Some [] r (App "" []) | Target _ r _ <- targets a]
        missing _ t = [v | v <- termUses t, v `notElem` known] ++ costs
    block env [] = (env, [])
    block env (s : ss) = let { (e, m) = one env s; (e', m') = block e ss } in (e', m ++ m')
    one env s = case s of
      If v c a b -> let (e, m) = terms env [c] in (v : env, m ++ snd (block e a) ++ snd (block e b))
      Later v t ts b -> let (e, m) = terms env (t : concat [[k, Some w r (App "" [])] | Target w r k <- ts]) in (v : env, m ++ snd (block e b))
      Replace v t b -> let (e, m) = terms env [t] in (v : env, m ++ snd (block e b))
      May v p b -> let { (e, m) = terms env [p]; (e', m') = block e b } in (v : e', m ++ m')
      EachPlayer v p b -> let { (e, m) = terms env [p]; (e', m') = block (v : e) b } in (e', m ++ m')
      Times n b -> let { (e, m) = terms env [n]; (e', m') = block e b } in (e', m ++ m')
      Block v b -> let (e, m) = block env b in (v : e, m)
      Act v p a -> bind v (terms env [p, a])
      Fact v a -> bind v (terms env [a])
      Choose v p r k -> bind v (terms env [p, k, Some [] r (App "" [])])
      Lasting v w o cs -> bind v (terms env (w : o : cs))
      Let x -> terms env [x]
    bind v (e, m) = (v : e, m)
    terms env ts = let e = concatMap termDefs ts ++ env in (e, [v | v <- concatMap termUses ts, v `notElem` e])

-- | Attached to itself, fighting itself: the sign of a wrong reference.
impossible :: [Ability] -> Bool
impossible = any odd_ . concatMap terms
  where
    terms a = concatMap (walkTerms (: [])) (body a ++ maybe [] (concatMap snd . snd) (modes a))
    odd_ t = case t of { App f [a, b] | f `elem` ["attach", "fights"] -> a == b; _ -> False }
    walkTerms f s = case s of
      Act _ _ t -> f t
      Fact _ t -> f t
      May _ _ b -> concatMap (walkTerms f) b
      If _ _ a b -> concatMap (walkTerms f) (a ++ b)
      EachPlayer _ _ b -> concatMap (walkTerms f) b
      Times _ b -> concatMap (walkTerms f) b
      Later _ _ _ b -> concatMap (walkTerms f) b
      Replace _ _ b -> concatMap (walkTerms f) b
      Block _ b -> concatMap (walkTerms f) b
      _ -> []

-- Printing --------------------------------------------------------------------------------------------------

type Names = M.Map Var String

-- | Only what is used gets a name, in order of definition.
naming :: [Ability] -> Names
naming as = M.fromList (zip [v | v <- nub (concatMap abilityDefs as), v `elem` used] (map (('$' :) . show) [1 :: Int ..]))
  where used = concatMap abilityUses as

face :: [Ability] -> [String]
face as = concatMap (ability (naming as)) as

indent :: [String] -> [String]
indent = map ("  " ++)

ability :: Names -> Ability -> [String]
ability n a = headline : indent (map (("only if " ++) . term n) (gate a) ++ map (("limit " ++) . term n) (limits a) ++ map (target n) (targets a) ++ concatMap (stmt n) (body a)
    ++ maybe [] (\(r, ms) -> ("choose " ++ range n r ++ " of these modes") : indent (concat [("mode " ++ show k) : indent (map (target n) ts ++ concatMap (stmt n) b) | (k, (ts, b)) <- zip [1 :: Int ..] ms])) (modes a))
  where
    headline = case form a of
      Spell -> "spell"
      Static -> "static"
      Triggered t -> "when " ++ term n t
      Activated c -> "pay " ++ intercalate "; " (concatMap (stmt n) c)
      Keyword t -> "keyword " ++ term n t
      AsEnters -> "as it enters"
      AdditionalCost -> "additional cost"
      AlternativeCost -> "alternative cost"
      Chapter c -> "chapter " ++ c
      Unread s ws t -> "unread at " ++ s ++ " (" ++ intercalate "; " ws ++ "): " ++ t

target :: Names -> Target -> String
target n (Target v r k) = "target " ++ named n v ++ range n r ++ " of " ++ term n k

named :: Names -> Var -> String
named n v = maybe "" (++ " = ") (M.lookup v n)

range :: Names -> Range -> String
range n (Range a b) = case b of
  Just c | c == a -> term n a
         | otherwise -> term n a ++ ".." ++ term n c
  Nothing -> term n a ++ " or more"

stmt :: Names -> Stmt -> [String]
stmt n s = case s of
  Act v p a -> [named n v ++ who p ++ term n a]
  Fact v a -> [named n v ++ term n a]
  Choose v p r k -> [named n v ++ who p ++ "choose " ++ range n r ++ " of " ++ term n k]
  May v p b -> (named n v ++ who p ++ "may") : sub b
  If v c a b -> (named n v ++ "if " ++ term n c) : sub a ++ (if null b then [] else "else" : sub b)
  EachPlayer v p b -> ("for each " ++ named n v ++ term n p) : sub b
  Times k b -> ("repeat " ++ term n k ++ " times") : sub b
  Lasting v w o cs -> [named n v ++ term n w ++ ": " ++ term n o ++ " " ++ intercalate ", " (map (term n) cs)]
  Later v e ts b -> (named n v ++ "later, when " ++ term n e) : indent (map (target n) ts) ++ sub b
  Replace v e b -> (named n v ++ "if " ++ term n e ++ " would happen, instead") : sub b
  Let x -> ["x = " ++ term n x]
  Block v b -> if M.member v n then (named n v ++ "do") : sub b else concatMap (stmt n) b
  where
    sub = indent . concatMap (stmt n)
    who p = if p == App "you" [] then "" else term n p ++ ": "

term :: Names -> Term -> String
term n t = case t of
  App f [] -> f
  App "and" xs -> "(" ++ intercalate " & " (map (term n) xs) ++ ")"
  App "or" xs -> "(" ++ intercalate " | " (map (term n) xs) ++ ")"
  App f xs -> f ++ "(" ++ intercalate ", " (map (term n) xs) ++ ")"
  Num k -> show k
  Ref v -> M.findWithDefault "UNDEFINED" v n
  Some v r p -> "some{" ++ named n v ++ (if r == Range (Num 1) (Just (Num 1)) then "" else range n r ++ " of ") ++ term n p ++ "}"
  Every v p -> "every{" ++ named n v ++ term n p ++ "}"
  As v p -> case M.lookup v n of { Just x -> "{" ++ x ++ " = " ++ term n p ++ "}"; _ -> term n p }
  Ability a -> "<" ++ intercalate " / " (map (dropWhile (== ' ')) (ability n a)) ++ ">"
