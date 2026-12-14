-- | The typed IR as text, for other software: S-expressions, written and read. `docs/ir-format.md` describes the form.
--
-- What is written is the canonical form (`plain` of the typed IR), so a meaning has one text. What is read is only a
-- program in shape: `Typed.typed` then checks it, and refuses what does not fit. The law, tested on every card:
-- what was written and read again is the same IR.
module Sexp (write, writeCard, Entry (..), readCards, apart) where

import Control.Monad.State.Strict (State, evalState, get, put)
import Data.Char (isAlpha, isAlphaNum, isDigit, isLower, isSpace, isUpper, toLower, toUpper)
import Data.List (intercalate)
import qualified Data.Map.Strict as M
import Data.Maybe (fromMaybe)
import Core hiding (ability, range, stmt, target, term)

-- | A word, a word kept exactly as it is (|so|), a text in quotes, a list with the line it starts on.
data Sx = W String | V String | T String | L Int [Sx]

-- Layout ----------------------------------------------------------------------------------------------------

layout :: Sx -> String
layout = intercalate "\n" . go 0
  where
    go :: Int -> Sx -> [String]
    go at x | at + length (flat x) <= 78 = [flat x]
    go at (L _ (h : xs)) =
      let (hd, rest) = span atom xs
          open = "(" ++ unwords (map flat (h : hd))
      in case rest of { [] -> [open ++ ")"]; c : more | condition h, at + length open + length (flat c) < 78, not (null more) -> close ((open ++ " " ++ flat c) : concatMap (map ("  " ++) . go (at + 2)) more); _ -> close (open : concatMap (map ("  " ++) . go (at + 2)) rest) }
    go _ x = [flat x]
    close ls = init ls ++ [last ls ++ ")"]
    condition h' = case h' of { W w -> w `elem` words "if triggered later replace may"; _ -> False }
    atom x = case x of { L _ _ -> False; _ -> True }

flat :: Sx -> String
flat x = case x of { W s -> s; V s -> "|" ++ s ++ "|"; T s -> s; L _ xs -> "(" ++ unwords (map flat xs) ++ ")" }

-- Words: the core's `counterSpell` is written counter-spell. Names of the game (Elf, Creature) start with a capital and
-- stay as they are. Whatever would not come back the same is written between bars.

word :: [String] -> String -> Sx
word reserved f
  | f == "?" = W f
  | '{' : _ <- f = W f
  | '"' : _ <- f = T f
  | f `notElem` map camel reserved, not (isName k), bare k, spoken k == f = W k
  | otherwise = V f
  where k = fromMaybe (kebab f) (lookup f aliases)

-- | Can stand without bars: letters, digits, - and _, or a sign of comparison.
bare :: String -> Bool
bare s = case s of { c : cs -> isAlpha c && all (\x -> isAlphaNum x || x `elem` "-_") cs || s `elem` words "< <= = >= >"; _ -> False }

-- | From the word in a file to the core's.
spoken :: String -> String
spoken k = fromMaybe (camel k) (M.lookup k unaliases)

-- | The grammar marks some words with a letter, to tell them from their homonyms. Files use plain words.
aliases :: [(String, String)]
aliases =
  [ ("powerS", "power"), ("toughnessS", "toughness"), ("manaValueS", "mana-value")
  , ("nameT", "name"), ("colorT", "color"), ("creatureTypeT", "creature-type"), ("cardTypeT", "card-type"), ("basicTypeT", "basic-land-type"), ("powerT", "power-trait"), ("toughnessT", "toughness-trait"), ("manaValueT", "mana-value-trait")
  , ("lessThan", "<"), ("atMostC", "<="), ("equalTo", "="), ("atLeastC", ">="), ("greaterThan", ">"), ("qCompared", "compare")
  , ("thisTurnW", "during-this-turn"), ("lastTurnW", "during-last-turn"), ("thisWayW", "in-this-way"), ("duringW", "during")
  , ("tappedP", "was-tapped"), ("castP", "was-cast") ] ++ [(w ++ "P", w) | w <- words "destroyed exiled sacrificed discarded revealed milled returned removed damaged countered drawn created"]
  ++ [(w ++ "A", w) | w <- words "modified prepared equipped enchanted goaded"]
  ++ [ ("connivesE", "connives"), ("commanderN", "commander-card"), ("plusQ", "plus"), ("payEnergyN", "pay-energy"), ("actN", "keyword-action"), ("pTCounter", "pt-counter"), ("basePT", "base-pt"), ("isA", "is") ]

unaliases :: M.Map String String
unaliases = M.fromList [(b, a) | (a, b) <- aliases]

kebab, camel :: String -> String
kebab f = case f of
  c : _ | isUpper c -> f
  _ -> concatMap (\c -> if isUpper c then ['-', toLower c] else [c]) f
camel s = case s of
  c : _ | isUpper c -> s
  _ -> go s
  where go x = case x of { '-' : c : r | isLower c -> toUpper c : go r; c : r -> c : go r; [] -> [] }

isName :: String -> Bool
isName s = case s of { 'v' : ds@(_ : _) -> all isDigit ds; _ -> s == "_" }

-- | Words with a fixed meaning where a term stands, and where a statement stands.
termWords, stmtWords, rangeWords :: [String]
termWords = words "some every as granted"
stmtWords = words "by as choose may if for-each repeat lasting later replace let-x block only-if limit target modes"
rangeWords = words "up-to at-least between"

-- Writing ---------------------------------------------------------------------------------------------------

-- | One ability, with the names of its card (`Core.naming`).
write :: Names -> Ability -> String
write n = layout . ability n

-- | A card: its name, its number, and the abilities of each face that has text, with the number of the face (the front is 1).
writeCard :: String -> String -> [(Int, [Ability])] -> String
writeCard title_ oracle faces = layout (list "card" (T (show title_) : list "oracle-id" [T (show oracle)] : case faces of
  [(1, as)] -> map (ability n) as
  _ -> [list "face" (W (show k) : map (ability n) as) | (k, as) <- faces]))
  where n = naming (concatMap snd faces)

list :: String -> [Sx] -> Sx
list h xs = L 0 (W h : xs)

ability :: Names -> Ability -> Sx
ability n a = case form a of
  Spell -> list "spell" rest
  Static -> list "static" rest
  Triggered t -> list "triggered" (term n t : rest)
  Activated c -> list "activated" (list "cost" (concatMap (stmt n) c) : rest)
  Keyword t -> list "keyword" (term n t : rest)
  AsEnters -> list "as-enters" rest
  AdditionalCost -> list "additional-cost" rest
  AlternativeCost -> list "alternative-cost" rest
  Chapter c -> list "chapter" (T (show c) : rest)
  Unread s ws t -> list "unread" (W s : L 0 (map (T . show) ws) : T (show t) : rest)
  where
    rest = [list "only-if" [term n t] | t <- gate a] ++ [list "limit" [term n t] | t <- limits a] ++ part (targets a) (body a)
      ++ maybe [] (\(r, ms) -> [list "modes" (range n r : [list "mode" (part ts b) | (ts, b) <- ms])]) (modes a)
    part ts b = map (target n) ts ++ concatMap (stmt n) b

target :: Names -> Target -> Sx
target n (Target v r k) = list "target" [name n v, range n r, term n k]

name :: Names -> Var -> Sx
name n v = W (maybe "_" (('v' :) . drop 1) (M.lookup v n))

range :: Names -> Range -> Sx
range n (Range a b) = case b of
  Just c | a == c -> case a of { App f xs@(_ : _) | f `elem` map camel rangeWords -> L 0 (V f : map (term n) xs); _ -> term n a }
         | a == Num 0 -> list "up-to" [term n c]
         | otherwise -> list "between" [term n a, term n c]
  Nothing -> list "at-least" [term n a]

stmt :: Names -> Stmt -> [Sx]
stmt n s = case s of
  Act v p a -> as v (list "by" [term n p, term n a])
  Fact v a -> as v (case a of { App f xs | f `elem` map camel stmtWords -> L 0 (V f : map (term n) xs); App f [] -> L 0 [word [] f]; _ -> term n a })
  Choose v p r k -> [list "choose" [name n v, term n p, range n r, term n k]]
  May v p b -> as v (list "may" (term n p : sub b))
  If v c a b -> as v (list "if" ([term n c, list "then" (sub a)] ++ [list "else" (sub b) | not (null b)]))
  EachPlayer v k b -> [list "for-each" (name n v : term n k : sub b)]
  Times k b -> [list "repeat" (term n k : sub b)]
  Lasting v w o cs -> as v (list "lasting" (map (term n) (w : o : cs)))
  Later v e ts b -> as v (list "later" (term n e : map (target n) ts ++ sub b))
  Replace v e b -> as v (list "replace" (term n e : sub b))
  Let x -> [list "let-x" [term n x]]
  Block v b -> if M.member v n then as v (list "block" (sub b)) else sub b
  where
    sub = concatMap (stmt n)
    as v x = [if M.member v n then list "as" [name n v, x] else x]

term :: Names -> Term -> Sx
term n t = case t of
  App f [] -> word [] f
  App f xs -> L 0 (word termWords f : map (term n) xs)
  Num k -> W (show k)
  Ref v -> case M.lookup v n of { Just _ -> name n v; Nothing -> W "?" }
  Some v r k -> list "some" [name n v, range n r, term n k]
  Every v k -> list "every" [name n v, term n k]
  As v x -> if M.member v n then list "as" [name n v, term n x] else term n x
  Ability a -> list "granted" [ability n a]

-- Reading ---------------------------------------------------------------------------------------------------

type Read_ = Either String

-- | A card of a file: its name, its number, its faces.
data Entry = Entry { title_ :: String, oracle_ :: String, faces_ :: [(Int, [Ability])] }

-- | All cards of a text, each or what is wrong with it and where. `;` starts a comment.
readCards :: String -> [Read_ Entry]
readCards s = case parse 1 s of
  Left e -> [Left e]
  Right xs -> map card_ xs

bad :: Sx -> String -> Read_ a
bad x w = Left ((case x of { L k _ | k > 0 -> "line " ++ show k ++ ": "; _ -> "" }) ++ w ++ ": " ++ cut (flat x))
  where cut t = if length t > 70 then take 67 t ++ "..." else t

parse :: Int -> String -> Read_ [Sx]
parse k0 s0 = do { (xs, k, r) <- many k0 s0; if null r then return xs else Left ("line " ++ show k ++ ": a closing bracket too many") }
  where
    many k s = case s of
      [] -> return ([], k, [])
      '\n' : r -> many (k + 1) r
      c : r | isSpace c -> many k r
      ';' : r -> many k (dropWhile (/= '\n') r)
      ')' : _ -> return ([], k, s)
      '(' : r -> do
        (xs, k', r') <- many k r
        case r' of { ')' : r'' -> more (L k xs) k' r''; _ -> Left ("line " ++ show k ++ ": this bracket is never closed") }
      '|' : r | (a, '|' : r') <- break (== '|') r -> more (V a) k r'
              | otherwise -> Left ("line " ++ show k ++ ": a bar is never closed")
      '"' : r -> do { (a, r') <- quote_ k r; more (T ('"' : a)) k r' }
      _ -> let (a, r) = break (\c -> isSpace c || c `elem` "()|\";") s in more (W a) k r
    more x k r = do { (xs, k', r') <- many k r; return (x : xs, k', r') }
    quote_ k s = case s of
      '"' : r -> return ("\"", r)
      '\\' : c : r -> (\(a, r') -> ('\\' : c : a, r')) <$> quote_ k r
      c : r | c /= '\n' -> (\(a, r') -> (c : a, r')) <$> quote_ k r
      _ -> Left ("line " ++ show k ++ ": a quotation mark is never closed")

card_ :: Sx -> Read_ Entry
card_ x = case x of
  L _ (W "card" : T t : L _ [W "oracle-id", T o] : xs) -> do
    fs <- if any isFace xs then mapM face_ xs else (\as -> [(1, as)]) <$> mapM ability_ xs
    return (Entry (text t) (text o) (evalState (mapM (mapM (mapM (fresh null))) fs) 1))
  _ -> bad x "expected (card \"name\" (oracle-id \"...\") ...)"
  where
    isFace y = case y of { L _ (W "face" : _) -> True; _ -> False }
    face_ y = case y of { L _ (W "face" : W k : as) | [(n, "")] <- reads k -> (,) n <$> mapM ability_ as; _ -> bad y "expected (face 1 ...)" }

-- | The abilities of a card as they come back from a file: a name that nothing uses is not written, and neither is a group that has one.
apart :: [[Ability]] -> [[Ability]]
apart fs = evalState (mapM (mapM (fresh (`M.notMember` naming (concat fs)))) fs) 1

-- | Every name that nothing uses becomes one of its own, so that no two things are taken for one.
fresh :: (Var -> Bool) -> Ability -> State Int Ability
fresh unused a = do
  f <- case form a of { Triggered t -> Triggered <$> term' t; Activated c -> Activated <$> block' c; Keyword t -> Keyword <$> term' t; x -> return x }
  g <- mapM term' (gate a)
  l <- mapM term' (limits a)
  ts <- mapM target' (targets a)
  b <- block' (body a)
  m <- mapM (\(r, ms) -> (,) <$> range' r <*> mapM (\(xs, y) -> (,) <$> mapM target' xs <*> block' y) ms) (modes a)
  return (Ability_ f g l ts b m)
  where
    var' :: Var -> State Int Var
    var' v = if unused v then do { k <- get; put (k + 1); return [0, k] } else return v
    target' (Target v r k) = Target <$> var' v <*> range' r <*> term' k
    -- exactly so many: both bounds are the same term and stay so
    range' (Range x y) | y == Just x = (\z -> Range z (Just z)) <$> term' x
                       | otherwise = Range <$> term' x <*> mapM term' y
    -- a group with a name that nothing uses is no group
    block' = fmap concat . mapM part
    part s = case s of { Block v b | unused v -> block' b; _ -> pure <$> stmt' s }
    term' t = case t of
      App f xs -> App f <$> mapM term' xs
      Some v r k -> Some <$> var' v <*> range' r <*> term' k
      Every v k -> Every <$> var' v <*> term' k
      As v x -> As <$> var' v <*> term' x
      Ability x -> Ability <$> fresh unused x
      _ -> return t
    stmt' s = case s of
      Act v p x -> Act <$> var' v <*> term' p <*> term' x
      Fact v x -> Fact <$> var' v <*> term' x
      Choose v p r k -> Choose <$> var' v <*> term' p <*> range' r <*> term' k
      May v p b -> May <$> var' v <*> term' p <*> block' b
      If v c x y -> If <$> var' v <*> term' c <*> block' x <*> block' y
      EachPlayer v k b -> EachPlayer <$> var' v <*> term' k <*> block' b
      Times n b -> Times <$> term' n <*> block' b
      Lasting v w o cs -> Lasting <$> var' v <*> term' w <*> term' o <*> mapM term' cs
      Later v e ts b -> Later <$> var' v <*> term' e <*> mapM target' ts <*> block' b
      Replace v e b -> Replace <$> var' v <*> term' e <*> block' b
      Let x -> Let <$> term' x
      Block v b -> Block <$> var' v <*> block' b

-- | The text between the quotation marks.
text :: String -> String
text t = case reads t of { [(s, "")] -> s; _ -> drop 1 (take (length t - 1) t) }

-- | v3 is the name [3]. An unused name is [], which nothing can refer to.
var :: Sx -> Read_ Var
var x = case x of { W "_" -> return []; W s@(_ : ds) | isName s -> return [read ds]; _ -> bad x "expected a name (v1) or _" }

ability_ :: Sx -> Read_ Ability
ability_ x = case x of
  L _ (W h : xs) -> case (h, xs) of
    ("spell", _) -> rest Spell xs
    ("static", _) -> rest Static xs
    ("triggered", e : ys) -> do { t <- term_ e; rest (Triggered t) ys }
    ("activated", L _ (W "cost" : c) : ys) -> do { b <- mapM stmt_ c; rest (Activated b) ys }
    ("keyword", k : ys) -> do { t <- term_ k; rest (Keyword t) ys }
    ("as-enters", _) -> rest AsEnters xs
    ("additional-cost", _) -> rest AdditionalCost xs
    ("alternative-cost", _) -> rest AlternativeCost xs
    ("chapter", T c : ys) -> rest (Chapter (text c)) ys
    ("unread", W s : L _ ws : T t : ys) | s `elem` words "parse reference compile type", all isText ws ->rest (Unread s [text w | T w <- ws] (text t)) ys
    _ -> bad x "not an ability"
  _ -> bad x "not an ability"
  where
    rest f ys = do
      let (gs, ys1) = heads "only-if" ys
          (ls, ys2) = heads "limit" ys1
          (ms, ys3) = case reverse ys2 of { L _ (W "modes" : m) : r -> (Just m, reverse r); _ -> (Nothing, ys2) }
      g <- mapM single gs
      l <- mapM single ls
      (ts, b) <- part ys3
      m <- case ms of
        Nothing -> return Nothing
        Just (r : zs) -> do { r' <- range_ r; bs <- mapM mode zs; return (Just (r', bs)) }
        Just [] -> bad x "modes without a number"
      return (Ability_ f g l ts b m)
    mode y = case y of { L _ (W "mode" : zs) -> part zs; _ -> bad y "expected (mode ...)" }
    isText y = case y of { T _ -> True; _ -> False }
    single y = case y of { L _ [_, t] -> term_ t; _ -> bad y "expected one condition" }

heads :: String -> [Sx] -> ([Sx], [Sx])
heads h = span (\y -> case y of { L _ (W g : _) -> g == h; _ -> False })

part :: [Sx] -> Read_ ([Target], [Stmt])
part xs = do { let { (ts, b) = heads "target" xs }; (,) <$> mapM target_ ts <*> mapM stmt_ b }

target_ :: Sx -> Read_ Target
target_ x = case x of { L _ [_, v, r, k] -> Target <$> var v <*> range_ r <*> term_ k; _ -> bad x "expected (target name number description)" }

range_ :: Sx -> Read_ Range
range_ x = case x of
  L _ [W "up-to", n] -> Range (Num 0) . Just <$> term_ n
  L _ [W "at-least", n] -> (`Range` Nothing) <$> term_ n
  L _ [W "between", a, b] -> (\p q -> Range p (Just q)) <$> term_ a <*> term_ b
  L _ (W h : _) | h `elem` rangeWords -> bad x "wrong number of parts"
  _ -> (\t -> Range t (Just t)) <$> term_ x

stmt_ :: Sx -> Read_ Stmt
stmt_ x = case x of
  L _ [W "as", v, y] -> do
    w <- var v
    s <- stmt_ y
    case s of
      Act _ p a -> return (Act w p a)
      Fact _ a -> return (Fact w a)
      May _ p b -> return (May w p b)
      If _ c a b -> return (If w c a b)
      Lasting _ d o cs -> return (Lasting w d o cs)
      Later _ e ts b -> return (Later w e ts b)
      Replace _ e b -> return (Replace w e b)
      Block _ b -> return (Block w b)
      _ -> bad x "this cannot be named with as"
  L _ (W h : xs) | h `elem` stmtWords -> case (h, xs) of
    ("by", [p, a]) -> Act [] <$> term_ p <*> term_ a
    ("choose", [v, p, r, k]) -> Choose <$> var v <*> term_ p <*> range_ r <*> term_ k
    ("may", p : b) -> May [] <$> term_ p <*> mapM stmt_ b
    ("if", [c, L _ (W "then" : a)]) -> (\c' a' -> If [] c' a' []) <$> term_ c <*> mapM stmt_ a
    ("if", [c, L _ (W "then" : a), L _ (W "else" : b)]) -> If [] <$> term_ c <*> mapM stmt_ a <*> mapM stmt_ b
    ("for-each", v : k : b) -> EachPlayer <$> var v <*> term_ k <*> mapM stmt_ b
    ("repeat", k : b) -> Times <$> term_ k <*> mapM stmt_ b
    ("lasting", w : o : cs) -> Lasting [] <$> term_ w <*> term_ o <*> mapM term_ cs
    ("later", e : ys) -> do { t <- term_ e; (ts, b) <- part ys; return (Later [] t ts b) }
    ("replace", e : b) -> Replace [] <$> term_ e <*> mapM stmt_ b
    ("let-x", [k]) -> Let <$> term_ k
    ("block", b) -> Block [] <$> mapM stmt_ b
    _ -> bad x "not a statement"
  L _ [y] | Just f <- plainWord y -> return (Fact [] (App f []))
  L _ (_ : _) -> Fact [] <$> term_ x
  _ -> bad x "not a statement"

plainWord :: Sx -> Maybe String
plainWord x = case x of { V f -> Just f; T s -> Just s; W s | isName s || all isDigit s || s == "?" -> Nothing; W ('{' : r) -> Just ('{' : r); W s | bare s -> Just (spoken s); _ -> Nothing }

term_ :: Sx -> Read_ Term
term_ x = case x of
  W s | Just k <- number s -> return (Num k)
      | isName s, s /= "_" -> Ref <$> var x
  L _ [W "some", v, r, k] -> Some <$> var v <*> range_ r <*> term_ k
  L _ [W "every", v, k] -> Every <$> var v <*> term_ k
  L _ [W "as", v, t] -> As <$> var v <*> term_ t
  L _ [W "granted", a] -> Ability <$> ability_ a
  L _ (W h : _) | h `elem` termWords -> bad x "wrong number of parts"
  L _ (h : xs@(_ : _)) | Just f <- plainWord h -> App f <$> mapM term_ xs
  _ | Just f <- plainWord x -> return (App f [])
    | otherwise -> bad x "not a term"
  where number s = case s of { '-' : ds@(_ : _) | all isDigit ds -> Just (negate (read ds)); ds@(_ : _) | all isDigit ds -> Just (read ds); _ -> Nothing }
