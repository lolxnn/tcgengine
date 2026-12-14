{-# LANGUAGE FlexibleContexts #-}
-- | Descriptions that run both ways: from a core term to the typed IR, checking sorts and places on the way, and back.
-- A word is declared once (`word "draw" number _Draw`), so the two directions cannot drift apart.
module Invertible where

import Control.Monad.State.Strict
import Data.List (find)
import qualified Data.Map.Strict as M
import Data.Maybe (isJust, listToMaybe, mapMaybe)
import Core (Term (App, Ref))
import qualified Core as C
import IR (Hole (..), Name, Place (..), Sort (..))
import Prism
import Wording (parts)

-- The state of the check -------------------------------------------------------------------------------------

-- | How often an object's place was known, left to the ability ("this"), or not known.
data Places = Places { known, ofThis, unknownPlace :: Int }

data Env = Env { sorts :: M.Map Name Sort, places :: Places, holes :: [String] }

-- | A word without a form becomes a hole in the next sort that can have one. A type error stops everything.
data Stop = NoForm String | Wrong String

type Check = StateT Env (Either Stop)

no, wrong :: String -> Check a
no = lift . Left . NoForm
wrong = lift . Left . Wrong

bind :: Name -> Sort -> Check ()
bind v s = modify (\e -> e {sorts = M.insert v s (sorts e)})

unknown :: String -> Term -> Check a
unknown place t = no (place ++ " " ++ case t of { App f xs -> f ++ "/" ++ show (length xs); C.Num _ -> "a number"; Ref _ -> "a name"; C.Some {} -> "some"; C.Every {} -> "every"; C.As {} -> "as"; C.Ability _ -> "an ability" })

-- Arguments --------------------------------------------------------------------------------------------------

-- | Arguments of a word: how many (-1: any number), whether these have the right shape, and the two directions.
data Args a = Args { arity :: Int, fits :: Env -> [Term] -> Bool, to :: [Term] -> Check a, from :: a -> Maybe [Term] }

infixr 6 &, &., .&

(&) :: Args a -> Args b -> Args (a, b)
x & y = Args
  { arity = if arity y < 0 then -1 else arity x + arity y
  , fits = \e ts -> length ts >= arity x && let (a, b) = splitAt (arity x) ts in fits x e a && fits y e b
  , to = \ts -> let (a, b) = splitAt (arity x) ts in (,) <$> to x a <*> to y b
  , from = \(a, b) -> (++) <$> from x a <*> from y b }

-- | The same, where one side says nothing.
(&.) :: Args a -> Args () -> Args a
x &. y = (x & y) `as` Prism fst (\a -> Just (a, ()))
(.&) :: Args () -> Args a -> Args a
x .& y = (x & y) `as` Prism snd (\a -> Just ((), a))

-- | Seen through a prism.
as :: Args a -> Prism b a -> Args b
as x p = x { to = fmap (build p) . to x, from = \b -> match p b >>= from x }

nil :: Args ()
nil = Args 0 (const null) (const (return ())) (const (Just []))

-- | One term, whatever it is.
term1 :: (Term -> Check a) -> (a -> Maybe Term) -> Args a
term1 f g = Args 1 (\_ ts -> length ts == 1) (\ts -> case ts of { [t] -> f t; _ -> no "one argument" }) (fmap pure . g)

-- | One term of this shape.
shape :: (Term -> Maybe a) -> (a -> Term) -> Args a
shape f g = Args 1 (\_ ts -> case ts of { [t] -> isJust (f t); _ -> False }) (\ts -> case ts of { [t] | Just a <- f t -> return a; t : _ -> unknown "argument" t; _ -> no "argument" }) (Just . pure . g)

exactly :: String -> Args ()
exactly w = shape (\t -> if t == App w [] then Just () else Nothing) (const (App w []))

ref :: Args Name
ref = shape (\t -> case t of { Ref v -> Just v; _ -> Nothing }) Ref

text :: Args String
text = shape (\t -> case t of { App w [] -> Just w; _ -> Nothing }) (`App` [])

ordinal :: Args Int
ordinal = shape (\t -> case t of { App w [] -> lookup w (zip ws [1 ..]); _ -> Nothing }) (\n -> App (ws !! (n - 1)) [])
  where ws = words "first second thirdO"

-- | One argument that is itself this word with these arguments.
inside :: String -> Args a -> Args a
inside w x = Args 1 (\e ts -> case ts of { [App f xs] -> f == w && fits x e xs; _ -> False })
  (\ts -> case ts of { [App _ xs] -> to x xs; _ -> no w }) (fmap (pure . App w) . from x)

list :: Args a -> Args [a]
list x = Args (-1) (\e -> all (fits x e . pure)) (mapM (to x . pure)) (fmap concat . mapM (from x))

-- | Nothing or one argument at the end.
opt :: Args a -> Args (Maybe a)
opt x = Args (-1) (\e ts -> null ts || fits x e ts) (\ts -> if null ts then return Nothing else Just <$> to x ts) (maybe (Just []) (from x))

-- | Nothing, or a list in one argument at the end.
optList :: Args [a] -> Args [a]
optList x = opt x `as` Prism (maybe [] id) (\xs -> Just (if null xs then Nothing else Just xs))

-- | One term: the conjunction of these.
conj :: Args a -> Args [a]
conj x = term1 (mapM (to x . pure) . parts) (\as_ -> (\ts -> case concat ts of { [t] -> t; ts' -> App "and" ts' }) <$> mapM (from x) as_)

-- | Only if the argument is of such a sort.
only :: (Sort -> Bool) -> Args a -> Args a
only f x = x { fits = \e ts -> fits x e ts && all (f . sortIn e) (take 1 ts) }

-- Words of enumerations --------------------------------------------------------------------------------------

class (Enum a, Bounded a) => Word_ a where names :: a -> String

wordOf :: Word_ a => a -> String
wordOf x = words (names x) !! fromEnum x

called :: Word_ a => String -> Maybe a
called w = lookup w [(wordOf x, x) | x <- [minBound .. maxBound]]

enum :: Word_ a => Args a
enum = shape (\t -> case t of { App w [] -> called w; _ -> Nothing }) (\x -> App (wordOf x) [])

-- Forms and sorts --------------------------------------------------------------------------------------------

-- | One way to say something of a sort.
data Form_ a = Form_ { try :: Env -> Term -> Maybe (Check a), out :: a -> Maybe Term }

word :: String -> Args b -> Prism a b -> Form_ a
word w x p = Form_ (\e t -> case t of { App f ts | f == w, fits x e ts -> Just (build p <$> to x ts); _ -> Nothing }) (\a -> App w <$> (match p a >>= from x))

-- | A word that stands alone for one value.
is :: String -> (a -> Bool) -> a -> Form_ a
is w eq a = word w nil (Prism (const a) (\x -> if eq x then Just () else Nothing))

-- | All words of an enumeration, alone.
each :: Word_ e => Prism a e -> Form_ a
each p = Form_ (\_ t -> case t of { App w [] -> return . build p <$> called w; _ -> Nothing }) (\a -> (\x -> App (wordOf x) []) <$> match p a)

-- | All words of an enumeration, each with these arguments.
verbs :: Word_ e => Args b -> Prism a (e, b) -> Form_ a
verbs x p = Form_ (\e t -> case t of { App w ts | Just v <- called w, fits x e ts -> Just ((\b -> build p (v, b)) <$> to x ts); _ -> Nothing })
  (\a -> match p a >>= \(v, b) -> App (wordOf v) <$> from x b)

-- | An argument as a form.
plainly :: Args b -> Prism a b -> Form_ a
plainly x p = Form_ (\e t -> if fits x e [t] then Just (build p <$> to x [t]) else Nothing) (\a -> match p a >>= from x >>= listToMaybe)

-- | Afterwards, something is different: given the arguments.
after :: ([Term] -> Check ()) -> Form_ a -> Form_ a
after f x = x { try = \e t -> (<* (case t of { App _ ts -> f ts; _ -> f [t] })) <$> try x e t }

-- | A sort: its forms, the first that fits. A sort without holes passes the failure on.
sort_ :: String -> Maybe (Prism a Hole) -> [Form_ a] -> Args a
sort_ place gap forms = term1 there back
  where
    there t = do
      e <- get
      let go = maybe (unknown place t) id (listToMaybe (mapMaybe (\f -> try f e t) forms))
      case (runStateT go e, gap) of
        (Right (a, e'), _) -> put e' >> return a
        (Left (NoForm w), Just p) -> do
          modify (\x -> x {holes = w : holes x})
          return (build p (Hole place t w (M.toList (sorts e))))
        (Left s, _) -> lift (Left s)
    back a = case gap >>= (`match` a) of
      Just h -> Just (said h)
      Nothing -> listToMaybe (mapMaybe (`out` a) forms)

-- Sorts of terms, known from the source ----------------------------------------------------------------------

sortOf :: Term -> Check Sort
sortOf t = gets (`sortIn` t)

sortIn :: Env -> Term -> Sort
sortIn e t = case t of
  Ref v -> M.findWithDefault Other v (sorts e)
  C.Some _ _ k -> kindSort k
  C.Every _ k -> kindSort k
  C.As _ x -> sortIn e x
  App f _ | playerWord f -> APlayer
          | f == "this" -> AnObject Nothing
          | f == "theCopy" || f == "nthOf" -> AnObject (Just Spell)
          | f == "host" -> AnObject (Just Permanent)
          | f == "theRest" || isJust (theOne t) -> AnObject (Just Card)
  App "both" [x, y] -> let s = sortIn e x in if s == AnObject Nothing then sortIn e y else s     -- "this" is where the other is
  App "and" _ | isJust (theOne t) -> AnObject (Just Card)
  _ -> Other

playerWord :: String -> Bool
playerWord f = f `elem` words "you chance defendingPlayer enchantedPlayer anyPlayer controllerOf ownerOf"

-- | "The sacrificed creature": the word for what was done, its name, and the description.
theOne :: Term -> Maybe (String, Name, [Term])
theOne t = case reverse (parts t) of
  App ('t' : 'h' : 'e' : w) [Ref v] : ks | w `notElem` ["Rest", "Copy"] -> Just (w, v, reverse ks)
  _ -> Nothing

kindSort :: Term -> Sort
kindSort k
  | any isPlayer ks && all (\x -> isPlayer x || not (solid x)) ks = APlayer
  | any mixed ks || any isPlayer ks = ObjectOrPlayer
  | otherwise = AnObject (placeOf ks)
  where
    ks = parts k
    isPlayer x = case x of
      App "or" ys -> any isPlayer ys && all (\y -> isPlayer y || isRef y) ys
      App f _ -> playerWord f || f `elem` ["player", "opponent"]
      _ -> False
    isRef y = case y of { Ref _ -> True; _ -> False }
    solid x = case x of { App "otherThan" _ -> False; _ -> True }
    mixed x = case x of { App "or" ys -> any isPlayer ys; _ -> False }

-- | Where things like this are. A description that names no place means a permanent (rule 109.2).
placeOf :: [Term] -> Maybe Place
placeOf ks
  | has ["source", "spellOrPermanent", "yourCommander"] = Nothing
  | has ["inPlay"] = Just Permanent
  | has ["inZone", "inHand", "revealedBy", "among", "card", "exiledWithSelf"] = Just Card
  | has ["spell", "spellOrAbility", "castBy", "activatedAbility", "triggeredAbility", "anyAbility"] = Just Spell
  | ors@(p : ps) <- concat [map (placeOf . parts) ys | App "or" ys <- ks] = if all (== p) ps then head ors else Nothing
  | otherwise = Just Permanent
  where has fs = isJust (find (\x -> case x of { App f _ -> f `elem` fs; _ -> False }) ks)

count :: Term -> Sort -> Check ()
count t s = modify (\e -> e {places = add (places e)})
  where add p | App "this" [] <- t = p {ofThis = ofThis p + 1}
              | AnObject (Just _) <- s = p {known = known p + 1}
              | otherwise = p {unknownPlace = unknownPlace p + 1}

-- | After this, they are there.
goes :: Maybe Place -> Term -> Check ()
goes p t = case t of
  Ref v -> bind v (AnObject p)
  C.Some v _ _ -> bind v (AnObject p)
  C.Every v _ -> bind v (AnObject p)
  C.As v _ -> bind v (AnObject p)
  App "both" xs -> mapM_ (goes p) xs
  _ -> return ()

-- | Checked, but nothing moves: what is asked about, not done.
still :: Args a -> Args a
still x = x { to = \ts -> do { s <- gets sorts; a <- to x ts; modify (\e -> e {sorts = M.union s (sorts e)}); return a } }
