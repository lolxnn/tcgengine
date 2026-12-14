-- | From the parsed sentences of an ability to one program in the core language.
-- What has no meaning here becomes a gap, never a guess; an ability with a gap is not complete.
module Elab (Env (..), Ctx (..), Elab, runElab, unitAbility, sentences, usedBy, gap, castsThis) where

import Control.Monad (zipWithM)
import Control.Monad.State.Strict
import Data.Char (isDigit, isUpper)
import Data.List (isInfixOf)
import qualified Data.Map.Strict as M
import qualified Data.Set as S
import Core hiding (ability, face, range, stmt, target, term)
import Refs hiding (reference)
import qualified Refs
import Tree (Path, Tree (..), nodes)

-- | Effect: "a creature" is a choice made then. Inline: it says that there is one.
data Ctx = Effect | Inline deriving Eq

data Env = Env
  { results :: M.Map Path Result   -- what each reference means
  , used :: S.Set Path             -- the phrases that something refers to
  , ctx :: Ctx
  , actor :: Term
  , within :: [Term]               -- what the verb adds to the thing it acts on: one sacrifices what one controls
  , modal :: Bool                  -- a list of modes follows
  , onSpell :: Bool                -- the card is an instant or sorcery: no thing is "other" than it
  , subject :: Term                -- the player that "each other player" leaves out
  , besides :: Maybe Term }        -- the thing that "other" leaves out, where the sentence says which

data St = St { pending :: [Stmt], declared :: [Target], sofar :: [Stmt], range_ :: Maybe Range, gaps :: [String] }

type Elab = State St

runElab :: Elab a -> (a, [String])
runElab m = let (a, s) = runState m (St [] [] [] Nothing []) in (a, reverse (gaps s))

gap :: String -> Elab ()
gap g = modify (\s -> s {gaps = g : gaps s})

usedBy :: [Result] -> S.Set Path
usedBy rs = S.fromList [path a | r <- rs, outcome r `elem` [Bound, ByRule], a : _ <- [found r]]

app0 :: String -> Term
app0 f = App f []

you, this :: Term
you = app0 "you"
this = app0 "this"

one :: Range
one = exactly (Num 1)

exactly :: Term -> Range
exactly n = Range n (Just n)

conj :: [Term] -> Term
conj ts = case concatMap flat ts of { [t] -> t; xs -> App "and" xs }
  where flat t = case t of { App "and" xs -> xs; _ -> [t] }

-- References ------------------------------------------------------------------------------------------------

leaves, actions :: [String]
leaves = words "It They Both DoubleThat OfThose UpToOfThose OfThem ThatOne Those ThatPlayer TheyPlayer ThatMuch YouDo YouDont DoneSo PlayerDoes PlayerDoesnt SearchedThisWay"
actions = words "DestroyedP ExiledP SacrificedP DiscardedP RevealedP MilledP ReturnedP TappedP CounteredP RemovedP CreatedP CastP DrawnP DamagedP TheRest TheCopy DamageThisWay LifeLostThisWay DamagePrevented ThisWayW"

-- | The phrase a reference means, if that is settled.
meaning :: Env -> Tree -> Elab (Maybe Tree)
meaning env t = case M.lookup (path t) (results env) of
  Just r | outcome r `elem` [Bound, ByRule], a : _ <- found r -> return (Just a)
         | otherwise -> Nothing <$ gap ("reference " ++ show (outcome r))
  Nothing -> Nothing <$ gap ("reference not looked up: " ++ name t)

denote :: Tree -> Term
denote a | name a == "Self" = this
         | name a `elem` ["Enchanted", "Equipped"] = hostOf a
         | name a `elem` ["DefendingPlayer", "EnchantedPlayer"] = app0 (low (name a))
         | name a `elem` kindHeads = app0 "itself"
         | otherwise = Ref (path a)
  where kindHeads = "KindOf" : postfix

-- | "Enchanted land": what this is attached to, and what it is called. The phrase and "it" must give the same term.
hostOf :: Tree -> Term
hostOf t = App "host" [fst (runElab (kind bare k)) | k <- args t]
  where bare = Env M.empty S.empty Inline you [] False False you Nothing

reference :: Env -> Tree -> Elab Term
reference env t = do
  m <- meaning env t
  case m of
    Nothing -> return (app0 "?")
    Just a -> case name t of
      "SearchedThisWay" -> return (App "searched" [App "libraryOf" [you], Ref (path a)])      -- and not only the graveyard
      f | f `elem` words "YouDo DoneSo PlayerDoes" -> return (App "done" [Ref (path a)])
        | f `elem` words "YouDont PlayerDoesnt" -> return (App "not" [App "done" [Ref (path a)]])
        | f `elem` actions -> return (App (low f) [Ref (path a)])
      "ThatMuch" -> return (App "amount" [denote a])
      "DoubleThat" -> return (App "times" [Num 2, App "amount" [denote a]])
      f | f `elem` ["OfThose", "UpToOfThose"] -> do
        n <- term env (head (args t))
        pick env t (if f == "OfThose" then exactly n else Range (Num 0) (Just n)) (App "among" [denote a])
      "OfThem" -> do n <- concat <$> mapM (fmap pure . term env) (args t)
                     pick env t (exactly (head (n ++ [Num 1]))) (App "among" [denote a])
      _ -> return (denote a)

-- Terms ----------------------------------------------------------------------------------------------------

-- | Functions that only carry syntax.
transparent :: [String]
transparent = words "KindOf TypedNoun Thing OneType OfType OfSubtype ToObjects ToPlayer PayCost Fixed KwOne Simple Value Many Equal MuchOf MuchEqual TokenLike Lit OfColor SuperAttr NamedCounter Just LastCost"

-- | A kind with something said after it.
postfix :: [String]
postfix = words "ControlledBy NotControlledBy CastBy Named OwnedBy Targeting Compared WithOn OnObject InHand ThatDid InPlay AttachedTo OfTheirChoice With Without InZone StatAtLeast StatAtMost StatIs ExiledWithSelf ThisWay AtRandom BlockingThat BlockedBy ThatIs WithGreatest Sharing SameAs DamagedBy SingleTarget OfTraitChoice OfYourChoice TargetingPlayer TargetingPlayerOr ControlledThen HeldBy TotalAtMost TotalAtLeast Differing"

term :: Env -> Tree -> Elab Term
term env t = do
  x <- raw env t
  return (case x of
    Ref _ -> x
    _ | x == this -> x
    Some v _ _ | v == path t -> x
    Every v _ | v == path t -> x
    App "?" _ -> x
    _ | path t `S.member` used env -> As (path t) x
      | otherwise -> x)

inner :: Env -> Env
inner env = env {ctx = Inline, within = []}

kind :: Env -> Tree -> Elab Term
kind env k = do
  x <- term (inner env) k
  return (conj (x : within env))

raw :: Env -> Tree -> Elab Term
raw env t = case (name t, args t) of
  (f, _) | f `elem` leaves || f `elem` actions -> reference env t
  ("Self", _) -> return this
  ("TriggersOnce", _) -> return (app0 "triggersOnceEachTurn")
  (f, []) | "_and_" `isInfixOf` f -> app0 "?" <$ gap "two names read as one"
  ("YouP", _) -> return you
  ("X", _) -> return (app0 "x")
  ("Single", _) -> return (Num 1)
  ("Minus", [n]) -> (\x -> case x of { Num k -> Num (negate k); _ -> App "minus" [x] }) <$> go n
  ("Plus", [n]) -> go n
  (f, [x]) | f `elem` transparent -> go x
  -- objects and players picked out
  ("Target", [k]) -> aim one k []
  ("AnotherTarget", [k]) -> do { o <- another k; aim one k [o] }
  ("UpToOneTarget", [k]) -> aim (upTo (Num 1)) k []
  ("UpToOneOther", [k]) -> do { o <- another k; aim (upTo (Num 1)) k [o] }
  ("OneOrTwoTargetsOf", [k]) -> aim (Range (Num 1) (Just (Num 2))) k []
  ("AnyNumberTargets", [k]) -> aim (Range (Num 0) Nothing) k []
  ("Targets", [n, k]) -> do { m <- go n; aim (exactly m) k [] }
  ("UpToTargets", [n, k]) -> do { m <- go n; aim (upTo m) k [] }
  ("TargetBoth", [a, b]) -> do { x <- aimAt a one a []; y <- aimAt b one b []; return (App "both" [x, y]) }
  ("SelfAndTarget", [k]) -> do { x <- aimAt k one k []; return (App "both" [this, x]) }
  ("SelfAndOtherTarget", [k]) -> do { x <- aimAt k (upTo (Num 1)) k [otherThan this]; return (App "both" [this, x]) }
  ("TargetPlayer", _) -> declare t one (app0 "player")
  ("TargetOpponent", _) -> declare t one (app0 "opponent")
  ("AnyTarget", _) -> declare t one (App "or" (map app0 ["creature", "player", "planeswalker", "battle"]))
  ("PlayerOrPlaneswalker", _) -> declare t one (App "or" (map app0 ["player", "planeswalker"]))
  ("OpponentOrPlaneswalker", _) -> declare t one (App "or" (map app0 ["opponent", "planeswalker"]))
  ("A", [k]) -> some one k []
  ("Another", [k]) | "Counters" `elem` map name (take 1 (nodes k)) -> some one k []      -- one more
                   | otherwise -> do { o <- other k; some one k [o] }
  ("Some", [n, k]) -> do { m <- go n; some (exactly m) k [] }
  ("Exactly", [n, k]) -> do { m <- go n; some (exactly m) k [] }
  ("UpTo", [n, k]) -> do { m <- go n; some (upTo m) k [] }
  ("UpToOne", [k]) -> some (upTo (Num 1)) k []
  ("AtMost", [n, k]) -> do { m <- go n; some (upTo m) k [] }
  ("AtLeast", [n, k]) -> do { m <- go n; some (Range m Nothing) k [] }
  ("AnyNumber", [k]) -> some (Range (Num 0) Nothing) k []
  ("No", [k]) -> Some (path t) (exactly (Num 0)) <$> kind env k
  ("OneOrOne", [a, b]) -> do { x <- kind env a; y <- kind env b; pick env t one (App "or" [x, y]) }
  ("YourChoiceOf", [a, b]) -> do { x <- kind env a; y <- kind env b; pick env {actor = you} t one (App "or" [x, y]) }
  ("OneAndOne", [a, b]) -> do { x <- kind env a; y <- kind env b; u <- pick env a one x; v <- pick env b one y; return (App "both" [u, v]) }
  ("Additional", [k]) -> some one k [app0 "additional" | "Counters" `notElem` map name (nodes k)]
  ("MoreOf", [n, k]) -> do { m <- go n; some (exactly m) k [] }
  ("OneToThreeTargetsOf", [k]) -> aim (Range (Num 1) (Just (Num 3))) k []
  ("SelfAndAtLeast", [n, k]) -> do { m <- go n; x <- kind env k; return (App "both" [this, Some (path t) (Range m Nothing) (conj [otherThan this, x])]) }
  ("TheOnes", [k]) -> Every (path t) <$> kind env k
  ("TheMany", [d, k]) -> do { x <- kind env k; y <- go d; return (Every (path t) (conj [x, App "thisWay" [y]])) }
  ("TheRestOf", [d]) -> (\y -> App "theRest" [y]) <$> go d
  -- where they come from is said once, for both
  ("AndAll", [o, k]) -> do { x <- term env o; y <- kind env {besides = Just (again x)} k; return (App "both" [x, Every (path k) y]) }
  -- "all other creatures that share a color with it": other than it
  (f, [k, s, o]) | f `elem` ["Sharing", "SameAs"], any ((== "Other") . name) (nodes k), name o `elem` words "It ThatOne Enchanted Equipped Self" -> do
    z <- term (inner env) o
    x <- term (inner env) {besides = Just (again z)} k
    y <- go s
    return (conj [x, App (low f) [y, z]])
  ("AndEachOther", [o, k]) -> do { x <- term env o; y <- kind env k; return (App "both" [x, Every (path k) (conj [otherThan (again x), y])]) }
  -- damage to objects or players
  ("OrAPlayer", [o]) | name o == "Target", [k] <- args o -> do { x <- kind env k; declare t one (App "or" [x, app0 "player"]) }
                     | name o == "A", [k] <- args o, ctx env == Inline -> do { x <- kind env k; return (Some (path t) one (App "or" [x, app0 "player"])) }
                     | otherwise -> app0 "?" <$ gap "which of two was meant"
  ("PlayerOr", [p, o]) | ctx env == Inline -> do { x <- go p; y <- go o; return (App "or" [x, y]) }
                       | otherwise -> app0 "?" <$ gap "which of two was meant"
  ("PlayerAnd", xs) -> App "both" <$> mapM go xs
  ("EachTwo", [a, b]) -> do { x <- kind env a; y <- kind env b; return (App "both" [Every (path a) x, Every (path b) y]) }
  ("EachOfUpTo", [n]) -> do { m <- go n; declare t (upTo m) anything }
  ("AnyOtherTarget", _) -> do { o <- another t; declare t one (conj [o, anything]) }
  ("OneOfOpponents", _) -> pick env {actor = you} t one (app0 "opponent")
  ("BothAttr", [a, b]) -> both a b
  ("OtherThan", [k, o]) -> do { x <- term (inner env) k; y <- term (inner env) o; return (conj [x, otherThan y]) }
  ("DoneBy", [k, p, d, w]) | name w == "ThisWayW" -> do { x <- term (inner env) k; y <- term (inner env) p; z <- go d; return (conj [x, App "doneBy" [exist y, App "thisWay" [z]]]) }
                           | otherwise -> do { x <- term (inner env) k; y <- term (inner env) p; z <- term (inner env) w; return (conj [x, App "doneBy" [exist y, app0 (low (name d)), z]]) }
  ("BeforeAttackers", _) -> return (App "and" [app0 "inYourTurn", app0 "beforeAttackers"])
  ("HadOn", [o, c]) | name c == "Plural" -> do { x <- go o; y <- mapM (kind env) (args c); return (App "hadOn" [x, Some (path c) (Range (Num 1) Nothing) (conj y)]) }
  ("AndTrigger", xs) -> App "or" <$> mapM go xs
  (f, _) | f `elem` ["OfThatType", "Lesser", "CreateThose"] -> app0 "?" <$ gap ("compared with what: " ++ f)
  ("OnThisWay", [e]) -> do { x <- go e; m <- meaning env t; return (App "thisWay" (x : maybe [app0 "?"] (\a -> [Ref (path a)]) m)) }
  ("SelfOr", [k]) -> (\x -> Some (path t) one (App "or" [this, conj [otherThan this, x]])) <$> kind env k
  ("SelfAndOthers", [k]) -> (\x -> Every (path t) (App "or" [this, conj [otherThan this, x]])) <$> kind env k
  (f, [k]) | f `elem` ["All", "Plural", "EachOf"] -> Every (path t) <$> kind env k
           | f `elem` ["Enchanted", "Equipped"] -> return (hostOf t)
  ("EachOfThese", [o]) -> go o
  ("EachAndEach", [k, p]) -> do { x <- Every (path k) <$> kind env k; y <- go p; return (App "both" [x, y]) }
  (f, []) | f `elem` ["EachPlayer", "AllPlayers", "EachPlayers"] -> return (Every (path t) (app0 "player"))
          | f `elem` ["EachOpponent", "YourOpponents", "EachOpponents"] -> return (Every (path t) (app0 "opponent"))
          | f == "EachOtherPlayer" -> return (Every (path t) (conj [otherThan (subject env), app0 "player"]))
          | f == "APlayer" -> pick env {actor = you} t one (app0 "player")
          | f == "AnOpponent" -> pick env {actor = you} t one (app0 "opponent")
  -- predicates
  ("Which", [a, k]) | name a == "Other" -> do { o <- if M.member (path a) (results env) then otherThan . maybe (app0 "?") denote <$> meaning env a else other k; y <- term (inner env) k; return (conj [o, y]) }
                    | otherwise -> both a k
  (f, xs) | f `elem` ["BecomesTarget", "BecomesTargetOf"], v <- path t ++ [-1], v `S.member` used env -> do { ys <- mapM go xs; return (App (low f) (ys ++ [Some v one (app0 "spellOrAbility")])) }
  ("Other", _) -> other t
  -- "your opponents control eight or more lands": together, so there are eight or more that one of them controls
  ("Controls", [p, o]) | name p == "YourOpponents", name o `elem` words "A Some Exactly AtLeast AtMost No" -> do
    q <- term (inner env) p
    x <- term (inner env) {within = [App "controlledBy" [q]]} o
    return (App "thereAre" [x])
  -- "if that player has more cards than each other player"
  (f, p : xs) | f `elem` ["HasThings", "Controls", "MoreLife"] -> do { x <- go p; ys <- mapM (term env {within = [], subject = again x}) xs; return (App (low f) (x : ys)) }
  (f, [a, k]) | f `elem` ["AlsoType", "AlsoSubtype"] -> both a k
  ("CardOf", [k]) -> tagged "card" k
  ("SpellOf", [k]) -> tagged "spell" k
  ("TokenOf", [k]) -> tagged "token" k
  ("AnyCard", _) -> return (app0 "card")
  ("AnySpell", _) -> return (app0 "spell")
  ("AnyToken", _) -> return (app0 "token")
  ("EitherType", xs) -> App "or" <$> mapM go xs
  ("AnyOfThree", xs) -> App "or" <$> mapM go xs
  (f, xs) | f `elem` ["KwTwo", "KwThree"] -> App "and" <$> mapM go xs
  ("MoreCosts", _) -> App "and" <$> mapM go (steps t)
  ("ActCost", [d]) -> doing d
  (f, k : xs) | f `elem` postfix -> do { x <- term (inner env) k; ys <- mapM (term (inner env)) xs; return (conj [x, App (low f) (map exist ys)]) }
  (f, k : _) | f `elem` ["OfChosenType", "OfChosenColor", "TheChosen", "TheExiled", "TheSacrificed", "TheDiscarded", "TheRevealed"] -> do
    x <- term (inner env) k
    m <- meaning env t
    return (conj [x, maybe (app0 "?") (\a -> App (low f) [Ref (path a)]) m])
  ("OfTheChosenColor", [n]) -> do { x <- go n; m <- meaning env t; return (App "ofChosenColor" (x : maybe [app0 "?"] (\a -> [Ref (path a)]) m)) }
  -- granted abilities: "it" inside them is settled inside them
  ("HasAbility", [a]) -> quoted env a
  ("Happens", [o, e]) -> do { x <- go o; event x <$> go e }
  -- "blocks or becomes blocked by X": X is there both times
  ("HappensEither", [o, d, e]) | name d == "Blocks", [x] <- args e, name e == "BecomesBlockedBy" -> do { a <- go o; b <- go x; return (App "blocksOrIsBlockedBy" [a, b]) }
  ("HappensEither", [o, d, e]) -> do { x <- go o; a <- go d; b <- go e; return (As (path t) (App "or" [event x a, event (again x) b])) }
  ("Acts", [p, d]) -> do { x <- go p; event x <$> doing d }
  ("Whenever", [e]) | name e == "WithinTurn" -> App "eachTimeThisTurn" <$> mapM go (args e)
  ("NextDo", [p, d]) -> do { x <- go p; y <- event x <$> doing d; return (App "nextTimeThisTurn" [y]) }
  (f, [e]) | f `elem` ["When", "Whenever"] -> go e
  (f, _) | f `elem` ["Symbol", "Generic", "Symbols", "Generics"] -> return (app0 (mana t))
  (f, xs) | all isDigit f, not (null f) -> return (Num (read f))
          | otherwise -> App (low f) <$> mapM go xs
  where
    go = term env {within = []}
    doing = deedTerm env
    steps c = case (name c, args c) of { ("MoreCosts", [x, y]) -> x : steps y; ("LastCost", [x]) -> [x]; _ -> [c] }
    otherThan x = App "otherThan" [x]
    anything = App "or" (map app0 ["creature", "player", "planeswalker", "battle"])
    -- among cards and spells, a spell is one itself
    other k | Just o <- besides env = return (otherThan o)
            | onSpell env, all ((`notElem` words "AnySpell SpellOf AnyCard CardOf") . name) (nodes k) = before
            | otherwise = return (otherThan this)
    -- "target creature ... another target creature"
    another k = do { ds <- gets (things . declared); if null ds then other k else before }
    before = do
      s <- get
      case things (declared s) ++ concatMap chosen (sofar s ++ pending s) of
        vs@(_ : _) -> return (otherThan (Ref (maximum vs)))       -- the last one said
        _ -> app0 "?" <$ gap "other than what"
    things ds = [v | Target v _ k <- ds, k `notElem` map app0 ["player", "opponent"]]
    chosen b = case b of { Choose v _ _ _ -> [v]; Block _ bs -> concatMap chosen bs; _ -> [] }
    upTo n = Range (Num 0) (Just n)
    aim = aimAt t
    aimAt at r k extra = do { x <- kind env k; declare at r (conj (extra ++ [x])) }
    -- "a card at random": chance chooses
    -- one "+1/+1 counter" is like another: nothing to choose
    some r k _ | name k == "Counters" = Some (path t) r <$> kind env k
    some r k extra | Just k' <- random k = do { x <- kind env k'; pick env {actor = app0 "chance"} t r (conj (extra ++ [x])) }
                   | otherwise = do { x <- kind env k; pick env t r (conj (extra ++ [x])) }
    random k = case args k of
      [x] | name k == "AtRandom" -> Just x
      x : xs | name k `elem` postfix -> (\y -> k {args = y : xs}) <$> random x
      _ -> Nothing
    -- "controlled by your opponents": by some opponent
    exist x = case x of { Every v p -> Some v one p; App f ys | f `elem` words "libraryOf handOf graveyardOf ownerOf controllerOf" -> App f (map exist ys); _ -> x }
    both a k = do { x <- term (inner env) a; y <- term (inner env) k; return (conj [x, y]) }
    tagged w k = (\x -> conj [app0 w, x]) <$> go k
    event x e = case e of { App "or" (y : ys) -> App "or" (event x y : map (event (again x)) ys); App f ys -> App f (x : ys); As v (App f ys) -> As v (App f (x : ys)); _ -> App "happens" [x, e] }
    -- the same thing again, not a second one
    again x = case x of { Some v _ _ -> Ref v; Every v _ -> Ref v; As v _ -> Ref v; _ -> x }

-- | Something done, as a term: in a trigger, a permission or a prohibition. Same heads as when it is done.
deedTerm :: Env -> Tree -> Elab Term
deedTerm env d = do
  b <- deed (inner env) d
  case b of
    [Act v _ x] -> return (if v `S.member` used env then As v x else x)
    _ -> app0 "?" <$ gap "several steps in one event"

mana :: Tree -> String
mana t = case (name t, args t) of
  ("Generic", [n]) -> "{" ++ name n ++ "}"
  ("Generics", [n, m]) -> "{" ++ name n ++ "}" ++ mana m
  ("Symbol", [m]) -> "{" ++ drop 5 (name m) ++ "}"
  ("Symbols", [m, n]) -> "{" ++ drop 5 (name m) ++ "}" ++ mana n
  _ -> "{?}"

-- | Names from the generated lexicon lose their prefix; names of functions start small.
low :: String -> String
low f = case break (== '_') f of
  (p, _ : w) | p `elem` words "type sub super counter kw kwc kwn kwnc act actn" -> w
  _ -> case f of { c : cs | isUpper c -> toEnum (fromEnum c + 32) : cs; _ -> f }

declare :: Tree -> Range -> Term -> Elab Term
declare t r k = do
  modify (\s -> if path t `elem` [v | Target v _ _ <- declared s] then s else s {declared = declared s ++ [Target (path t) r k]})
  return (Ref (path t))

pick :: Env -> Tree -> Range -> Term -> Elab Term
pick env t r k
  | ctx env == Effect = Ref (path t) <$ modify (\s -> s {pending = pending s ++ [Choose (path t) (actor env) r k]})
  | otherwise = return (Some (path t) r k)

quoted :: Env -> Tree -> Elab Term
quoted env a = do
  let parts = said a
      said x = case (name x, args x) of { ("LastSentence", [y]) -> [y]; ("MoreText", [y, z]) -> y : said z; _ -> [x] }
      rs = concat (concat (resolveIn True [map Just parts]))
      env' = env {results = M.fromList [(path (Refs.reference r), r) | r <- rs], used = usedBy rs, ctx = Effect, actor = you, within = [], modal = False, onSpell = False, subject = you, besides = Nothing}
      (b, gs) = runElab (sentences env' False False parts)
  mapM_ gap gs
  return (Ability b)

-- Statements -----------------------------------------------------------------------------------------------

-- | Run a step; the choices it makes come just before it.
flush :: Elab [Stmt] -> Elab [Stmt]
flush m = do
  old <- gets pending
  modify (\s -> s {pending = []})
  b <- m
  new <- gets pending
  modify (\s -> s {pending = old})
  return (new ++ b)

statement :: Env -> Tree -> Elab [Stmt]
statement env t = case (name t, args t) of
  ("One", [c]) -> clause env c
  (f, [c, s]) | f `elem` ["And", "ThenS"] -> do
    a <- clause env c
    together a <$> statement env s
  -- "if ~ was kicked, it also deals 4 damage to target player": a target only then
  ("If", [k, c]) | name k == "Kicked" -> do
    old <- gets (length . declared)
    b <- branch id k c
    x <- cond k
    let only n = App "onlyIf" [x, n]
    modify (\s -> let (as, bs) = splitAt old (declared s) in s {declared = as ++ [Target v (Range (only lo) (only <$> hi)) d | Target v (Range lo hi) d <- bs]})
    return b
  ("If", [k, c]) -> branch id k c
  (f, [k, c, s]) | f `elem` ["IfAnd", "IfThen"] -> do { x <- cond k; b <- clause env c; d <- statement env s; return [If (path t) x (together b d) []] }
  ("IfWhere", [k, c, q]) -> flush (do { x <- cond k; n <- term env q; b <- clause env c; return [Let n, If (path t) x b []] })
  ("ForEachPlayer", [p, c]) -> each (do { q <- raw env p; b <- clause env c; return (case q of { Every v k -> [EachPlayer v k b]; _ -> [EachPlayer (path p) q b] }) })
  ("ForEachThing", [k, c]) -> each (do { x <- cond k; b <- clause env c; return [EachPlayer (path t) x b] })
  -- each time it happens this turn, with targets of its own
  ("ThisTurnWhenever", [e, b]) -> do
    outer <- gets declared
    modify (\z -> z {declared = []})
    x <- cond e
    d <- statement env {ctx = Effect} b
    mine <- gets declared
    modify (\z -> z {declared = outer})
    return [Later (path t) (App "eachTimeThisTurn" [x]) mine d]
  ("DuringOthersTurns", [c]) -> (\b -> [If (path t) (App "while" [app0 "notYourTurn"]) b []]) <$> clause env c
  ("NextTime", [w, c]) -> do { x <- would w; b <- clause then_ c; return [Replace (path t) (App "nextTime" [x]) b] }
  ("PreventThat", [w]) -> (\x -> [Replace (path t) x [prevented []]]) <$> would w
  ("NextTimePrevent", [w]) -> (\x -> [Replace (path t) (App "nextTime" [x]) [prevented []]]) <$> would w
  ("PreventSome", [w, n]) -> do { x <- would w; m <- term env n; return [Replace (path t) x [prevented [m]]] }
  ("AsLongAs", [k, c]) -> branch (\x -> App "while" [x]) k c
  -- "you may play that card for as long as ...": a permission that lasts, not an offer made once
  ("ForAsLongAs", [k, c]) | name c == "May", [p, a] <- args c, name a == "Just", [d] <- args a -> do
    x <- cond k
    q <- cond p
    if take 4 (name d) `elem` ["Play", "Cast"]
      then do { y <- deedTerm env d; return [Lasting (path t) (App "forAsLongAs" [x]) q [App "may" [y]]] }
      -- "you may gain control of it for as long as ...": offered once, and then it lasts
      else do
        b <- flush (deed env {actor = q} d)
        return [May (path c) q [case y of { Act v w z -> Lasting v (App "forAsLongAs" [x]) w [z]; _ -> y } | y <- b]]
  ("ForAsLongAs", [k, c]) -> branch (\x -> App "forAsLongAs" [x]) k c
  (u, xs) | u `elem` ["Unless", "UnlessDo"], Just (first, rest) <- lastStep (last xs) -> do
    a <- clause env first
    b <- statement env t {args = init xs ++ [rest]}
    return (a ++ b)
  ("Unless", [k, c]) -> branch (\x -> App "not" [x]) k c
  ("DuringYourTurn", [c]) -> (\b -> [If (path t) (App "while" [app0 "yourTurn"]) b []]) <$> clause env c
  ("InsteadIf", [k, c]) -> do
    x <- cond k
    new <- clause env c
    m <- meaning env t
    case m of
      Nothing -> return new
      Just a -> do
        let instead old = If (path t) x (map (same_ old . said_ old) new) [old]
            -- "exile it if A. Exile it instead if B": the same is done, so it is A that B replaces
            change_ y = case y of
              If _ _ [old] [] | label old == Just (path a), map acts [old] == map acts new -> Just (instead y)
              _ | label y == Just (path a) -> Just (instead y)
                | otherwise -> Nothing
        patchWhere change_ "instead" >> return []
  ("Replace", [w, c]) -> do { x <- would w; b <- clause then_ c; return [Replace (path t) x b] }
  ("UnlessDo", [p, d, c]) -> flush (do
    p' <- term env p
    let (q, once) = case p' of { As v x -> (Ref v, \y -> [EachPlayer v x y]); _ -> (p', id) }   -- named before both halves
    pay <- flush (deed env {actor = q} d)
    b <- clause env c
    let unless x = once[May (path t) q pay, If (path t ++ [-1]) (App "not" [App "done" [Ref (path t)]]) x []]
    return (case b of
      [Block _ [EachPlayer v w x]] | v `elem` termUses q -> [EachPlayer v w (unless x)]        -- each decides alone
      [EachPlayer v w x] | v `elem` termUses q -> [EachPlayer v w (unless x)]
      _ -> unless b))
  ("WhereX", [c, q]) -> flush (do { x <- term env q; b <- clause env c; return (Let x : b) })
  (f, _) -> [] <$ gap ("statement " ++ f)
  where
    cond = term (inner env)
    acts b = case b of { Block _ [y] -> acts y; Act _ p x -> Just (p, x); Fact _ x -> Just (you, x); _ -> Nothing }
    -- "until end of turn, A gets this and B gets that", "A gets this and B gets that until end of turn": both.
    -- "A gets x and B gets x, where x is": x holds for both. "Destroy it and it can't be regenerated": one thing
    together a b
      | [Lasting _ _ _ [App "cantBeRegenerated" []]] <- b = follow a b
      | any (stmtHas x_) a' = lets ++ a' ++ rest
      | otherwise = a' ++ lets ++ rest
      where
        spans ys = [w | Lasting _ w _ _ <- concatMap bare ys, w `elem` map app0 ["thisTurn", "untilYourNextTurn"]]
        bare y = case y of { Block _ ys -> concatMap bare ys; _ -> [y] }
        lend ys zs = case spans ys of { w : _ -> map (inside (\y -> case y of { Lasting v u o cs | u == app0 "always" -> Lasting v w o cs; _ -> y })) zs; _ -> zs }
        a' = lend b a
        (lets, rest) = span (\y -> case y of { Let _ -> True; _ -> False }) (lend a b)
    -- "creatures you control get A; those creatures get B instead": the phrase stands in both branches
    said_ old = onTerms (\x -> case x of { Ref v | p : _ <- [p | p@(Every w _) <- everyIn old, w == v] -> p; _ -> x })
    prevented = Fact (path t ++ [-1]) . App "preventThatDamage"
    -- a target for each player would be one for each; the core language declares targets once
    each m = do
      n <- gets (length . declared)
      b <- m
      k <- gets (length . declared)
      if k > n then b <$ gap "a target for each" else return b
    -- "it deals 5 damage instead": to the same
    same_ old x = case (x, dealt old) of { (Act v p (App "createThose" [n, _]), _) | [(h, ks)] <- made old -> Act v p (App h (n : ks)); (Fact v (App "dealSame" [o, n]), [r]) -> Fact v (App "deal" (o : n : r)); (Block v [y], _) -> Block v [same_ old y]; _ -> x }
    made old = case old of { Act _ _ (App h (_ : ks)) | h `elem` ["create", "createCopy"] -> [(h, ks)]; Block _ b -> concatMap made b; _ -> [] }
    dealt old = case old of { Fact _ (App "deal" (_ : _ : r)) -> [r]; Block _ b -> concatMap dealt b; _ -> [] }
    everyIn old = case old of { Lasting _ _ o@(Every _ _) _ -> [o]; Act _ _ (App _ xs) -> [o | o@(Every _ _) <- xs]; Fact _ (App _ xs) -> [o | o@(Every _ _) <- xs]; Block _ b -> concatMap everyIn b; _ -> [] }
    branch f k c = do { x <- cond k; b <- clause env c; return [If (path t) (f x) b []] }
    -- what is done instead is done then, also where the ability is static
    then_ = env {ctx = Effect}
    would w = case (name w, args w) of
      (f, [o, e]) | f `elem` ["WouldHappen", "WouldHappenNow"] -> do
        x <- term (inner env) o
        y <- term (inner env) e
        return ((if f == "WouldHappenNow" then now else id) (by_ x y))
      -- "that many": how much would be dealt
      (f, xs) | f `elem` ["DamageWould", "DamageWouldNow"] -> (if f == "DamageWould" then id else now) . named w . App "damageDealt" <$> mapM (term (inner env)) xs
      ("WouldDoNow", [p, d]) -> now <$> would w {name = "WouldDo", args = [p, d]}
      (_, [p, d]) -> do { x <- term (inner env) p; y <- deedTerm env d; return (by_ x y) }
      (f, _) -> app0 "?" <$ gap ("event " ++ f)
    now h = App "thisTurn" [h]
    named w x = if path w `S.member` used env then As (path w) x else x
    by_ x y = case y of { App g ys -> App g (x : ys); As v (App g ys) -> As v (App g (x : ys)); _ -> App "happens" [x, y] }

-- | "A, then B unless C": the condition is about B alone.
lastStep :: Tree -> Maybe (Tree, Tree)
lastStep c = case (name c, args c) of
  ("Do", [p, a]) | name a == "Then", [d, b] <- args a ->
    let first = Tree (path c ++ [-2]) "Do" [p, Tree (path a) "Just" [d]]
        rest = Tree (path c) "Do" [p, b]
    in case lastStep rest of { Just (x, y) -> Just (x {args = [p, Tree (path a) "Then" [d, args x !! 1]]}, y); _ -> Just (first, rest) }
  _ -> Nothing

-- | Change a statement said before.
patch :: Path -> (Stmt -> Stmt) -> String -> Elab ()
patch p f = patchWhere (\x -> if label x == Just p then Just (f x) else Nothing)

-- | The outermost statement that the change applies to.
patchWhere :: (Stmt -> Maybe Stmt) -> String -> Elab ()
patchWhere f what = do
  s <- get
  let (new, n) = runState (mapM go (sofar s)) (0 :: Int)
  if n == 1 then put s {sofar = new} else gap (what ++ " without a statement to change")
  where
    go x | Just y <- f x = y <$ modify (+ 1)
         | otherwise = case x of
             If v c a b -> If v c <$> mapM go a <*> mapM go b
             May v q b -> May v q <$> mapM go b
             EachPlayer v q b -> EachPlayer v q <$> mapM go b
             Times n b -> Times n <$> mapM go b
             Later v e ts b -> Later v e ts <$> mapM go b
             Replace v e b -> Replace v e <$> mapM go b
             Block v b -> Block v <$> mapM go b
             _ -> return x

clause :: Env -> Tree -> Elab [Stmt]
clause env t = fmap named_ $ flush $ case (name t, args t) of
  -- "an opponent sacrifices a creature at end of combat": everything is chosen then
  ("Do", [p, a]) | name a == "Just", [x] <- args a, name x `elem` ["AtStep", "AtEndOfCombat"], d : s <- args x -> do
    w <- case s of { [y] -> (\z -> App "atBeginning" [z]) <$> inl y; _ -> return (app0 "endOfCombat") }
    b <- flush (by p (\e -> flush (deed e d)))
    return [Later (path x) w [] b]
  ("Do", [p, a]) -> by p (\e -> action e a)
  ("May", [p, a]) -> by p (\e -> (\b -> [May (path t) (actor e) b]) <$> action e a)
  ("MayHave", [p, d]) -> (\b -> [May (path t) you b]) <$> by p (\e -> flush (deed e d))
  ("MayAnd", [p, a, b]) -> by p (\e -> do { x <- flush (deed e a); y <- flush (deed e b); return [May (path t) (actor e) x, May (path t ++ [-1]) (actor e) y] })
  ("MayHaveFight", [a, b]) -> (\x -> [May (path t) you [Fact (path t ++ [-1]) x]]) <$> call "fights" [a, b]
  ("MayHaveBe", [o, p]) | name p == "DamageAsUnblocked" -> (\x -> [May (path t) you [Fact (path t ++ [-1]) x]]) <$> call "assignDamageAsUnblocked" [o]      -- asked each time
  ("MayHaveBe", [o, p]) -> do { x <- go o; cs <- changes p; return [May (path t) you [Lasting (path t ++ [-1]) (app0 "thisTurn") x cs]] }
  ("DealTwo", [o, n, d, m, r]) -> do { x <- call "deal" [o, n, d]; y <- call "deal" [o, m, r]; return [Fact (path t) x, Fact (path t ++ [-1]) y] }
  ("Occurs", [o, e]) -> do { x <- inl o; y <- inl e; return [Fact (path t) (case y of { App f ys -> App f (x : ys); _ -> App "happens" [x, y] })] }
  ("BaseBecomes", [o, s, q]) -> do { x <- go o; y <- call "baseBecomes" [s, q]; return [Lasting (path t) (app0 "thisTurn") x [y]] }
  ("MayHaveDeal", [o, n, d]) -> (\x -> [May (path t) you [Fact (path t ++ [-1]) x]]) <$> call "deal" [o, n, d]
  ("MayDuring", [w, p, d]) -> do { x <- inl w; q <- inl p; y <- deedTerm env d; return [Lasting (path t) x q [App "may" [y]]] }
  ("PlayerCant", [p, d]) -> do { q <- inl p; y <- deedTerm env d; return [Lasting (path t) (app0 "always") q [App "cannot" [y]]] }
  ("PlayerCantNow", [p, d]) -> do { q <- inl p; y <- deedTerm env d; return [Lasting (path t) (app0 "thisTurn") q [App "cannot" [y]]] }
  ("RatherThanCost", [d]) -> deed env d
  -- "a creature destroyed this way can't be regenerated": whichever it is
  ("Static", [o, p]) | name o == "A" -> do { x <- Every (path o) <$> kind env (head (args o)); cs <- changes p; return [Lasting (path t) (app0 "always") x cs] }
  ("Static", [o, p]) -> lasting "always" o p
  ("ThisTurnly", [o, p]) -> lasting "thisTurn" o p
  ("UntilYourNextTurn", [o, p]) -> lasting "untilYourNextTurn" o p
  ("Gains", [o, k]) -> do { x <- go o; y <- go k; return [Lasting (path t) (app0 "noEnd") x [App "has" [y]]] }
  (f, xs) | f `elem` words "PreventTo PreventToYou PreventBy PreventNext PreventCombatDamage RedirectNext AllMustBlockNow PreventToAndByNow" ->
    (\x -> [Fact (path t) (App "thisTurn" [x])]) <$> call (low f) xs
  ("DealEach", [o, n, d, k]) -> do { x <- call "deal" [o, n, d]; y <- inl k; return (several (App "numberOf" [y]) [Fact (path t) x]) }
  -- which counters it enters with is said, not chosen
  (f, o : c : xs) | f `elem` words "EntersWith EntersTappedWith EntersWithEach" -> do { x <- go o; y <- inl c; zs <- mapM inl xs; return [Fact (path t) (App (low f) (x : y : zs))] }
  ("GetEmblem", [a]) -> (\x -> [Act (path t) you (App "getEmblem" [x])]) <$> quoted env a
  (f, xs) -> fact (low f) xs
  where
    named_ b = case b of { [x] | label x == Just (path t) -> [x]; _ -> [Block (path t) (map (inside own) b)] }
    -- "any player may ...": the name is for what all of them do; the offer to each has its own
    own x = case x of { May v p b | v == path t -> May (v ++ [-3]) p b; _ -> x }
    go = term env
    inl = term (inner env)
    call f xs = App f <$> mapM go xs
    fact f xs = (\x -> [Fact (path t) x]) <$> call f xs
    -- "enchanted creature gets +1/+1 for each other creature": other than the enchanted one
    lasting w o p = do
      x <- go o
      let about = case x of { App "host" _ -> Just x; Ref _ | name o `elem` words "It ThatOne Target" -> Just x; _ -> Nothing }
          others = any ((== "Other") . name) (nodes p) && any ((== "type_Creature") . name) (nodes p)
      cs <- changed (if others then env {besides = about} else env) p
      return [Lasting (path t) (app0 w) x cs]
    changes = changed env
    -- every player in turn, or the one player meant
    by p m
      | name p `elem` words "EachPlayer EachOpponent YourOpponents EachOtherPlayer AllPlayers" = do
          q <- raw env p
          b <- m env {actor = Ref (path p)}
          return (case q of { Every v k -> [EachPlayer v k b]; _ -> b })
      | name p == "YouAnd", [o] <- args p = do { x <- term env o; b <- m env {actor = Ref (path p)}; return [EachPlayer (path p) (App "or" [you, x]) b] }
      -- a player that something later speaks of is named once
      | otherwise = do
          q <- term env p
          case q of { As v x -> (\b -> [EachPlayer v x b]) <$> m env {actor = Ref v}; _ | bare q == q -> m env {actor = q}
                         | otherwise -> first q <$> m env {actor = bare q} }
    -- "the exiled card's owner may cast that card": the card is named where its owner is first spoken of
    bare = change (\x -> case x of { As v _ -> Ref v; _ -> x })
    first q b = case b of
      Act v p a : r | p == bare q -> Act v q a : r
      May v p a : r | p == bare q -> May v q a : r
      Block v a : r -> Block v (first q a) : r
      _ -> b

-- | What a property changes about the thing that has it.
changed :: Env -> Tree -> Elab [Term]
changed env p = case (name p, args p) of
  (f, ps) | f `elem` ["AndProp", "Prop3"] -> concat <$> mapM (changed env) ps
  ("HasBoth", [k, a]) -> do { x <- term (inner env) k; y <- quoted env a; return [App "has" [x], y] }
  ("HasTwo", [a, b]) -> mapM (quoted env) [a, b]
  ("AndLocked", [q]) -> (++ [app0 "activatedAbilitiesCantBeActivated"]) <$> changed env q
  ("BecomesCopyExcept", [o, q]) -> do { x <- term (inner env) o; c <- exceptions env q; return [App "becomesCopy" [x, c]] }
  _ -> pure <$> term (inner env) p

exceptions :: Env -> Tree -> Elab Term
exceptions env p = App "except" <$> changed env p

action :: Env -> Tree -> Elab [Stmt]
action env t = case (name t, args t) of
  ("Just", [d]) -> flush (deed env d)
  -- "exile it at end of combat, then return it": both then
  ("Then", [d, a]) | name d `elem` ["AtStep", "AtEndOfCombat"] -> do
    x <- flush (deed env d)
    y <- action env a
    case x of { [Later v e ts b] -> return [Later v e ts (b ++ y)]; _ -> return (x ++ y) }
  -- "play lands and cast spells from your graveyard": both from there
  ("AndDo", [d, a]) | name d == "Play", [c] <- args a, name c `elem` ["CastFrom", "CastFreeFrom"], [_, z] <- args c ->
    (++) <$> flush (deed env d {name = "PlayFrom", args = args d ++ [z]}) <*> action env a
  (f, [d, a]) | f `elem` ["Then", "AndDo", "Comma"] -> (++) <$> flush (deed env d) <*> action env a
  (f, _) -> [] <$ gap ("action " ++ f)

-- | One thing done. Verbs that differ only in wording share a head; what a verb implies is added.
deed :: Env -> Tree -> Elab [Stmt]
deed env t = case (name t, args t) of
  ("ForEach", [d, k]) -> do { n <- term (inner env) k; b <- flush (deed env d); return (several (App "numberOf" [n]) b) }
  ("AtStep", [d, s]) -> do { x <- term (inner env) s; b <- flush (deed env d); return [Later (path t) (App "atBeginning" [x]) [] b] }
  ("AtEndOfCombat", [d]) -> (\b -> [Later (path t) (app0 "endOfCombat") [] b]) <$> flush (deed env d)
  -- which counters is said, not chosen
  (f, o : rest) | f `elem` words "PutOn Remove RemoveAmong Distribute GetCounters", "Counters" `elem` map name (nodes o) -> do { k <- term (inner env) o; xs <- mapM go rest; act (low f) (k : xs) }
  ("Sacrifice", [o]) -> do { x <- implied [App "controlledBy" [me]] o; act "sacrifice" [x] }
  ("Discard", [o]) -> do { x <- implied [hand] o; act "discard" [x] }
  ("PutOnBoth", [c, o, d, q]) -> do { x <- deed env t {name = "PutOn", args = [c, o]}; y <- deed env (Tree (path t ++ [-1]) "PutOn" [d, q]); return (x ++ y) }
  ("OrDeed", [a, b]) | name a == "Play", name b `elem` ["CastFrom", "CastFreeFrom"], [_, z] <- args b -> deed env t {args = [a {name = "PlayFrom", args = args a ++ [z]}, b]}
  ("UntapMoreThan", xs) -> rename "untapMoreThanInUntapStep" xs
  ("OrDeed", [a, b]) -> do { x <- deedTerm env a; y <- deedTerm env b; act (if ctx env == Inline then "or" else "eitherOf") [x, y] }
  ("ForEachOf", [d, o]) -> do { n <- term (inner env) o; b <- flush (deed env d); return (several (App "numberOf" [n]) b) }
  ("InsteadOfPut", [d, o, z]) -> do { x <- go o; y <- go z; b <- flush (deed env d); return [Replace (path t) (App "move" [x, y]) b] }
  ("InsteadOfAnywhere", [d, o]) -> do { x <- go o; b <- flush (deed env d); return [Replace (path t) (App "move" [x, app0 "anywhere"]) b] }
  ("CreateCopyExcept", [n, o, p]) -> do { x <- go n; y <- go o; c <- exceptions env p; act "createCopy" [x, y, c] }
  ("CopyExcept", [o, p]) -> do { x <- go o; c <- exceptions env p; act "copy" [x, c] }
  ("CreateWithBoth", [n, k, w, a]) -> do { x <- go n; y <- go k; u <- go w; z <- quoted env a; act "create" [x, y, App "with" [u], z] }
  ("SearchBoth", [o]) -> searching [App "libraryOf" [me], App "graveyardOf" [me]] o
  ("SearchOf", [p, o]) -> do { q <- term (inner env) p; searching [App "libraryOf" [q]] o }
  ("PutOntoRest", [o, z, a, b]) -> do
    w <- from z
    x <- on [App "inZone" [w]] o
    y <- go a
    u <- go b
    return [Act (path t) me (App "move" [x, y]), Act (path t ++ [-1]) me (App "move" [App "theRest" [w], u])]
  ("Search", [o]) -> do
    x <- flush (pure <$> (Fact (path t ++ [-1]) <$> on [App "inZone" [App "libraryOf" [me]]] o))
    return (Act (path t) me (App "searchLibrary" []) : [c | c@(Choose {}) <- x])
  ("RevealFrom", [o, z]) -> do { y <- from z; x <- on [App "inZone" [y]] o; act "reveal" [x] }
  -- in an event the spell has left that zone already
  (f, [o, z]) | ctx env == Inline, Just g <- lookup f [("CastFrom", "cast"), ("CastFreeFrom", "castFree"), ("PlayFrom", "play")] -> do { y <- from z; x <- go o; act g [x, App "from" [y]] }
  (f, [o, z]) | Just g <- lookup f [("CastFrom", "cast"), ("CastFreeFrom", "castFree"), ("PlayFrom", "play")] -> do { y <- from z; x <- on [App "inZone" [y]] o; act g [x] }
  ("ChooseFrom", [o]) -> do
    m <- meaning env t
    _ <- term env {within = [App "revealedBy" [maybe (app0 "?") (Ref . path) m]], ctx = Effect} o
    return []
  -- choosing is done by the phrase itself; what is chosen may be referred to
  ("ChooseTarget", [o]) -> do { x <- go o; if path t `S.member` used env then act "chosen" [x] else return [] }
  ("ChooseSome", [n]) -> do
    k <- go n
    let r = M.lookup (path t) (results env)
    if modal env && maybe True ((/= Bound) . outcome) r
      then [] <$ modify (\s -> s {range_ = Just (exactly k)})
      else do { m <- meaning env t; return [Choose (path t) me (exactly k) (App "among" [maybe (app0 "?") denote m])] }
  (f, [o, z]) | f `elem` ["Put", "ReturnTo"] -> do { x <- go o; y <- go z; act "move" [x, y] }
  (f, [o, a, z]) | f `elem` ["PutOnto", "Return"] -> do { w <- from a; x <- on [App "inZone" [w]] o; y <- go z; act_ (moved w x y) }
  ("PutWithRest", [o, a, b]) -> do
    x <- go o
    y <- go a
    m <- meaning env t
    z <- go b
    return [Act (path t) me (App "move" [x, y]), Act (path t ++ [-1]) me (App "move" [App "theRest" [maybe (app0 "?") (Ref . path) m], z])]
  ("ShuffleInto", [o, z]) -> do { x <- go o; y <- go z; return [Act (path t) me (App "move" [x, y]), Act (path t ++ [-1]) me (App "shuffle" [])] }
  ("Exile", [o]) -> do { x <- go o; act "move" [x, app0 "exile"] }
  -- "exile that many cards from the top": the top ones, nobody picks
  ("ExileFrom", [o, z]) | name z == "TopOf", n : ks <- args o, [k] <- if null ks then [n] else ks, map name (nodes k) == ["KindOf", "AnyCard"] ->
    do { m <- if null ks then return (Num 1) else go n
       ; xs <- mapM go (args z)
       -- later sentences speak of the cards, or of the exiling
       ; let top = Act (if path o `S.member` used env then path o else path t) me (App "exileTop" (m : xs))
       ; return (if label top == Just (path o) && path t `S.member` used env then [Block (path t) [top]] else [top]) }
  ("ExileFrom", [o, z]) -> do { y <- from z; x <- on [App "inZone" [y]] o; act_ (moved y x (app0 "exile")) }
  ("ShuffleFrom", [o, z, y]) -> do { w <- from z; x <- on [App "inZone" [w]] o; u <- go y; return [Act (path t) me (moved w x u), Act (path t ++ [-1]) me (App "shuffle" [])] }
  ("ExileWith", [o, c]) -> do { x <- go o; k <- go c; return [Act (path t) me (App "move" [x, app0 "exile"]), Act (path t ++ [-1]) me (App "putOn" [k, x])] }
  ("GainControlThisTurn", [o]) -> (\x -> [Lasting (path t) (app0 "thisTurn") me [App "gainControl" [x]]]) <$> go o
  ("CreateWithAbility", [n, k, a]) -> do { x <- go n; y <- go k; z <- quoted env a; act "create" [x, y, z] }
  (f, xs) -> rename (low f) xs
  where
    -- what is described takes its origin into the description; "it" and ~ cannot, so the move says it
    moved y x z | x == this || isRef x && not (any (`elem` picks) [name n | n <- take 1 (args t)]) = App "move" [x, z, App "from" [y]]
                | otherwise = App "move" [x, z]
    isRef x = case x of { Ref _ -> True; _ -> False }
    picks = words "A Some Another UpTo UpToOne AtMost AtLeast AnyNumber Exactly Target AnotherTarget UpToOneTarget UpToOneOther Targets UpToTargets AnyNumberTargets OneOrTwoTargetsOf OfThem OneOrOne"
    act_ x = return [Act (path t) me x]
    me = actor env
    searching zs o = do
      x <- flush (pure <$> (Fact (path t ++ [-1]) <$> on [App "inZone" [case zs of { [z] -> z; _ -> App "or" zs }]] o))
      return (Act (path t) me (App "search" zs) : [c | c@(Choose {}) <- x])
    hand = App "inZone" [App "handOf" [me]]
    go = term env {within = []}
    from = term (inner env)           -- where something comes from describes it
    on ws = term env {within = ws}
    implied ws = on (if ctx env == Inline then [] else ws)
    act f xs = return [Act (path t) me (App f xs)]
    rename f xs = mapM go xs >>= act f

-- | "Lose 1 life for each": once, that much. Only what is not a matter of how much is repeated.
several :: Term -> [Stmt] -> [Stmt]
several n b = case b of
  [Act v p (App f (m : xs))] | f `elem` words "gainLife loseLife draw mill create createCopy payLife payMana addMana" -> [Act v p (App f (times m : xs))]
                             | f `elem` ["putOn", "remove"], Just m' <- more m -> [Act v p (App f (m' : xs))]
  [Fact v (App "deal" (o : m : xs))] -> [Fact v (App "deal" (o : times m : xs))]
  [Choose w q r k, a@(Act _ _ (App _ (Ref w' : _)))] | w == w' -> [Choose w q (scaled r) k, a]
  _ -> [Times n b]
  where
    times m = if m == Num 1 then n else App "times" [m, n]
    scaled (Range a c) = Range (times a) (times <$> c)
    more m = case m of { Some v r k -> Just (Some v (scaled r) k); As v m' -> As v <$> more m'; _ -> Nothing }

-- Abilities -------------------------------------------------------------------------------------------------

-- | "You may cast ~ without paying its mana cost", "... as though it had flash": about casting the card, so not
-- something it does when it resolves.
castsThis :: Tree -> Bool
castsThis t
  | name t `elem` words "LastSentence MoreText" = False      -- inside quotation marks ~ is something else
  | name t `elem` words "Did DidNot DoesNot Acts NextDo" = False      -- "if you cast ~ during your main phase": a fact
  | name t `elem` words "Cast CastFree CastFrom CastFreeFrom CastAsFlash", o : _ <- args t, name o == "Self" = True
  | otherwise = any castsThis (args t)

-- | The sentences of one ability. The first says what kind it is; the others continue it.
-- inMode: it is a mode, or a chapter: an effect, whatever its wording.
sentences :: Env -> Bool -> Bool -> [Tree] -> Elab Ability
sentences env0 spell inMode said_ = do
  (f, g) <- case ts of { t : _ -> opening t; [] -> return (Static, []) }
  let env = env0 {subject = case f of { Triggered t | v : _ <- whose t -> Ref v; _ -> you }}
  ls <- concat <$> zipWithM (continue env f) [0 :: Int ..] ts
  s <- get
  if any (stmtHasHead "dealSame") (sofar s) then gap "damage to whom" else return ()
  if any (stmtHasHead "createThose") (sofar s) then gap "which tokens" else return ()
  let (f', b) = settle f (sofar s)
  return (Ability_ f' g ls (whereX b (declared s)) b (fmap (\r -> (r, [])) (range_ s)))
  where
    -- "whenever a player does this, each other player": other than that player
    whose t = case t of { App _ (x : _) | Some v _ (App p []) <- x, p `elem` ["player", "opponent"] -> [v]; App _ (x@(App _ _) : _) -> whose x; _ -> [] }
    -- a target described with x: its value belongs into the description
    whereX b ds = case [x | Let x <- b] of
      [x] -> [Target v (Range (put x lo) (put x <$> hi)) (put x k) | Target v (Range lo hi) k <- ds]
      _ -> ds
    put x = change (\y -> if y == x_ then x else y)
    ts = [case (name t, args t) of { ("Say", [x]) -> x; _ -> t } | t <- said_]
    plain | spell || inMode = Spell
          | otherwise = Static
    -- "whenever a creature dies this turn, ..." in a spell, a mode or a chapter sets up a trigger; it is not one
    delayed e = inMode || any ((== "WithinTurn") . name) (nodes e)
    opening t = case (name t, args t) of
      (f, e : _) | f `elem` ["Triggered", "TriggeredIf"], delayed e -> return (Spell, [])
      ("Triggered", [e, _]) -> (\x -> (Triggered x, [])) <$> term (inner env0) e
      ("TriggeredIf", [e, k, _]) -> do { x <- term (inner env0) e; y <- term (inner env0) k; return (Triggered x, [y]) }
      ("Activated", [c, _]) -> (\x -> (Activated x, [])) <$> costs env0 c
      (f, _) | f `elem` ["AdditionalCost", "AdditionalCostMay"] -> return (AdditionalCost, [])
             | f `elem` words "AsEnters AsEntersMay EnterAsCopy EnterAsCopyExcept EnterAsCopyOf EnterAsCopyOfExcept" -> return (AsEnters, [])
      _ | any (\x -> name x == "RatherThanCost" || name x == "CastFree" && castsThis x) (nodes t) -> return (AlternativeCost, [])
        | castsThis t -> return (Static, [])
        | otherwise -> return (plain, [])
    emit :: Elab [Stmt] -> Elab [Term]
    emit m = m >>= \b -> [] <$ modify (\s -> s {sofar = follow (sofar s) b})
    continue env f n t = case (name t, args t) of
      ("Restrict", [r]) -> pure <$> term (inner env) r
      -- "this ability costs less to activate": about using it, not something it does
      ("Plain", [o]) | Activated _ <- f, [c] <- args o, name c == "Static", [a, p] <- args c, name a == "ThisAbility" -> changed env p
      ("Plain", [s]) | f == Static, not inMode -> do
        b <- statement (body_ env f) s
        old <- gets sofar
        -- "if damage would be dealt to ~, prevent it. Remove a counter from ~.": a static ability does nothing by itself
        case reverse old of
          Replace v e r : before | not (null b), all does b ->
            -- "the damage prevented this way": by the step inside
            let here = case r of { [x] | Just w <- label x -> map (onTerms (\x' -> if x' == Ref v then Ref w else x')) b; _ -> b }
                whole = case follow [Replace v e r] here of { [x] -> x; _ -> Replace v e (r ++ here) }
            in [] <$ modify (\z -> z {sofar = reverse (whole : before)})
          _ -> emit (return b)
      ("Plain", [s]) -> emit (statement (body_ env f) s)
      ("Continue", [s]) -> emit (statement (body_ env f) s)
      ("Otherwise", [s]) -> do
        b <- statement (body_ env f) s
        m <- meaning env t
        case m of
          Just a -> [] <$ patch (path a) (otherwise_ b) "otherwise"
          Nothing -> return []
      ("Triggered", [e, s]) | n == 0, not (delayed e) -> emit (statement env s)
                            | otherwise -> later env e [] s
      ("TriggeredIf", [e, k, s]) | n == 0, not (delayed e) -> emit (statement env s)
                                 | otherwise -> later env e [k] s
      ("Activated", [_, s]) | n == 0 -> emit (statement env s)
      ("AdditionalCost", [d]) -> emit (flush (deed env d))
      ("AsEnters", [c]) -> emit ((\x -> [Act (path t) you (App "choose" [x])]) <$> term env c)
      ("AsEntersMay", [d]) -> emit ((\b -> [May (path t) you b]) <$> flush (deed env d))
      ("EnterAsCopy", [k]) -> emit ((\x -> [May (path t) you [Fact (path t ++ [-1]) (App "enterAsCopy" [Some (path k) one x])]]) <$> term (inner env) k)
      ("AdditionalCostMay", [d]) -> emit ((\b -> [May (path t) you b]) <$> flush (deed env d))
      ("EnterAsCopyExcept", [k, p]) -> emit (do { x <- term (inner env) k; c <- exceptions env p; return [May (path t) you [Fact (path t ++ [-1]) (App "enterAsCopy" [Some (path k) one x, c])]] })
      ("EnterAsCopyOf", [o]) -> emit ((\x -> [May (path t) you [Fact (path t ++ [-1]) (App "enterAsCopy" [x])]]) <$> term (inner env) o)
      ("EnterAsCopyOfExcept", [o, p]) -> emit (do { x <- term (inner env) o; c <- exceptions env p; return [May (path t) you [Fact (path t ++ [-1]) (App "enterAsCopy" [x, c])]] })
      (i, _) | take 5 i == "Idiom" -> emit (return [Fact (path t) (app0 (low i))])
      (i, _) -> [] <$ gap ("sentence " ++ i ++ " in the middle of an ability")
    does x = case x of { Act {} -> True; Fact _ (App "deal" _) -> True; Times _ b -> all does b; May _ _ b -> all does b; If _ _ a b -> all does (a ++ b); Block _ b -> all does b; _ -> False }
    body_ env f = case f of { Static | not inMode -> env {ctx = Inline}; _ -> env }
    otherwise_ b x = case x of
      -- "you may, if so. Otherwise": also when you may and do not
      If v c a _ | m@(May w _ _) : _ <- reverse (concatMap opened a) -> If v c (a ++ [If (w ++ [-3]) (App "not" [App "done" [Ref w]]) b []]) b
                 | otherwise -> If v c a b
      _ -> x
    opened x = case x of { Block _ b -> concatMap opened b; _ -> [x] }
    later env e ks s = emit (do
      outer <- gets declared
      modify (\z -> z {declared = []})
      x <- term (inner env) e
      ys <- mapM (term (inner env)) ks
      b <- statement env s
      own <- gets declared
      modify (\z -> z {declared = outer})
      return [Later (path e) x own (if null ys then b else [If (path e ++ [-1]) (conj ys) b []])])

-- | A sentence that speaks of something which exists only inside the branch before it belongs to that branch.
follow :: [Stmt] -> [Stmt] -> [Stmt]
follow before new = case reverse before of
  x : xs | [Lasting _ _ o [App "cantBeRegenerated" []]] <- concatMap open new, Just y <- forGood o x -> reverse (y : xs)
         | Just o <- mapM entering new, moves o x -> reverse xs ++ new ++ [x]
         | not (any denies new), Just y <- into x -> reverse (y : xs)
  _ -> before ++ new
  where
    -- "if you didn't ... this way" is not part of the branch where you did
    denies x = case x of { Block _ [y] -> denies y; If _ (App "didNot" _) _ _ -> True; _ -> False }
    -- "put it onto the battlefield. It enters with ...": known before it enters
    entering x = case x of
      Block _ [y] -> entering y
      If _ _ [y] [] -> entering y
      Fact _ (App "entersWith" (o : _)) -> Just o
      _ -> Nothing
    moves os x = case x of
      Block _ [y] -> moves os y
      Act _ _ (App f (y : _)) -> not (null os) && f `elem` ["move", "castFree"] && all (`names` y) os
      _ -> False
    uses = concatMap stmtUses new
    speaks ds = any (`elem` uses) ds
    open x = case x of { Block _ b -> concatMap open b; _ -> [x] }
    -- "destroy it. It can't be regenerated.": a way of destroying it
    forGood o x = case x of
      Act v p (App "destroy" [y]) | names o y || App "thisWay" [App "destroyedP" [Ref v]] `elem` parts o -> Just (Act v p (App "destroy" [y, app0 "cantBeRegenerated"]))
      Block v b | y : ys <- reverse b, Just z <- forGood o y -> Just (Block v (reverse (z : ys)))
      If v c a [] | y : ys <- reverse a, Just z <- forGood o y -> Just (If v c (reverse (z : ys)) [])
      Later v e ts b | y : ys <- reverse b, Just z <- forGood o y -> Just (Later v e ts (reverse (z : ys)))
      May v p b | y : ys <- reverse b, Just z <- forGood o y -> Just (May v p (reverse (z : ys)))
      _ -> Nothing
    parts o = case o of { Every _ p -> parts p; As _ p -> parts p; App "and" xs -> xs; _ -> [o] }
    names o y = o == y || case (o, y) of
      (Ref v, Every w _) -> v == w
      (Ref v, As w _) -> v == w
      (Ref v, App "both" ys) -> all (names (Ref v)) ys
      _ -> False
    -- "if you do, return it later. It gains haste.": what the consequence did, goes on
    goesOn b = case (concatMap open new, reverse (concatMap open b)) of
      (Lasting _ _ o _ : _, Act _ _ (App _ (y : _)) : _) -> names o y
      (Lasting _ _ _ _ : _, [Later _ _ _ c]) -> goesOn c
      _ -> False
    offer c = case c of { App "done" _ -> True; _ -> False }
    into x = case x of
      If v c a b | not (null b), speaks (concatMap stmtDefs b) -> Just (If v c a (follow b new))
                 | speaks (termDefs c ++ concatMap stmtDefs a) || null b && offer c && goesOn a -> Just (If v c (follow a new) b)
      Later v e ts b | speaks ([w | Target w _ _ <- ts] ++ termDefs e ++ concatMap stmtDefs b) || goesOn b -> Just (Later v e ts (follow b new))
      Replace v e b | speaks (termDefs e ++ concatMap stmtDefs b) -> Just (Replace v e (follow b new))
      Block v [y] -> (\z -> Block v [z]) <$> into y
      _ -> Nothing

-- | "Always" is for static abilities. An effect without an end lasts; a spell that only speaks of itself is static.
settle :: Form -> [Stmt] -> (Form, [Stmt])
settle f b
  | f == Spell, not (null [() | x <- b, not (isLet x)]), all (\x -> isLet x || aboutItself x) b = (Static, map tidy b)
  | f `elem` [Static, AsEnters] = (f, map tidy b)
  | otherwise = (f, map (tidy . ends) b)
  where
    always = app0 "always"
    isLet x = case x of { Let _ -> True; _ -> False }
    aboutItself x = case x of
      Block _ c -> not (null c) && all (\y -> isLet y || aboutItself y) c
      Lasting _ w o _ -> w == always && o == this
      If _ _ a c -> all aboutItself (a ++ c)
      _ -> False
    -- "this ability costs less to activate" holds as long as the ability is there
    ends = inside (\x -> case x of { Lasting v w o cs | w == always, o /= app0 "thisAbility" ->Lasting v (app0 "noEnd") o cs; _ -> x })
    -- "as long as" is how long it lasts
    tidy = inside (\x -> case x of
      If _ (App h [c]) [Lasting v w o cs] [] | h `elem` ["while", "forAsLongAs"], w `elem` [always, app0 "noEnd"] -> Lasting v (App h [c]) o cs
      If _ (App "forAsLongAs" [c]) [Block v [Act _ p a]] [] -> Lasting v (App "forAsLongAs" [c]) p [a]
      If _ (App "forAsLongAs" [c]) [Act v p a] [] -> Lasting v (App "forAsLongAs" [c]) p [a]
      _ -> x)

-- | Change the terms of a statement.
onTerms :: (Term -> Term) -> Stmt -> Stmt
onTerms f0 = inside (\s -> case s of
  Act v p a -> Act v (go p) (go a)
  Fact v a -> Fact v (go a)
  Choose v p r k -> Choose v (go p) r (go k)
  If v c a b -> If v (go c) a b
  Times n b -> Times (go n) b
  Let n -> Let (go n)
  Lasting v w o cs -> Lasting v w (go o) (map go cs)
  _ -> s)
  where go = change f0

change :: (Term -> Term) -> Term -> Term
change f x = f (case x of { App g xs -> App g (map (change f) xs); As v p -> As v (change f p); Some v (Range a b) p -> Some v (Range (change f a) (change f <$> b)) (change f p); Every v p -> Every v (change f p); _ -> x })

x_ :: Term
x_ = app0 "x"

has :: Term -> Term -> Bool
has y x = y == x || case x of { App _ xs -> any (has y) xs; As _ p -> has y p; Some _ (Range a b) p -> has y a || maybe False (has y) b || has y p; Every _ p -> has y p; _ -> False }

stmtHas :: Term -> Stmt -> Bool
stmtHas y s = not (null (walk (const []) (\t -> [[] | has y t]) s))

stmtHasHead :: String -> Stmt -> Bool
stmtHasHead h s = not (null (walk (const []) (\t -> [[] | headed t]) s))
  where headed t = case t of { App g xs -> g == h || any headed xs; _ -> False }

-- | Apply a change everywhere, innermost first.
inside :: (Stmt -> Stmt) -> Stmt -> Stmt
inside g x = g (case x of
  If v c a b -> If v c (go a) (go b)
  May v p b -> May v p (go b)
  EachPlayer v p b -> EachPlayer v p (go b)
  Times n b -> Times n (go b)
  Later v e ts b -> Later v e ts (go b)
  Replace v e b -> Replace v e (go b)
  Block v b -> Block v (go b)
  _ -> x)
  where go = map (inside g)

costs :: Env -> Tree -> Elab [Stmt]
costs env t = case (name t, args t) of
  ("MoreCosts", [c, cs]) -> (++) <$> cost c <*> costs env cs
  ("LastCost", [c]) -> cost c
  (f, _) -> [] <$ gap ("cost " ++ f)
  where
    cost c = case (name c, args c) of
      ("ActCost", [d]) -> flush (deed env d)
      ("PayCost", [m]) -> return [Act (path c) you (App "payMana" [app0 (mana m)])]
      _ -> (\x -> [Act (path c) you x]) <$> term env c

-- | A keyword, or the head of a list of modes.
unitAbility :: Env -> Bool -> Tree -> Elab (Maybe Ability)
unitAbility env spell t = case (name t, args t) of
  ("KeywordUnit", [k]) -> (\x -> Just (Ability_ (Keyword x) [] [] [] [] Nothing)) <$> term (inner env) k
  ("ModalUnit", [c]) -> head_ (if spell then Spell else Static) c
  ("ModalTriggered", [e, c]) -> do { x <- term (inner env) e; head_ (Triggered x) c }
  ("ModalActivated", [k, c]) -> do { x <- costs env k; head_ (Activated x) c }
  ("ClassLevel", [k, n]) -> do { x <- costs env k; y <- term env n; return (Just (Ability_ (Activated x) [] [] [] [Fact (path t) (App "becomeLevel" [y])] Nothing)) }
  _ -> return Nothing
  where
    head_ f c = do
      r <- case (name c, args c) of
        ("Choose", [n]) -> exactly <$> term env n
        ("ChooseOneOrBoth", _) -> return (Range (Num 1) (Just (Num 2)))
        ("ChooseOneOrMore", _) -> return (Range (Num 1) Nothing)
        (g, _) -> one <$ gap ("choice " ++ g)
      ts <- gets declared
      return (Just (Ability_ f [] [] ts [] (Just (r, []))))
