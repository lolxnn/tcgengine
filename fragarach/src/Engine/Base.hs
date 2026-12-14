{-# LANGUAGE OverloadedStrings #-}
-- | The backend's common ground: the headers file, the S-expressions it writes and their layout, a refusal,
-- and the state `E` of the writer. Part of the engine backend (arch: fragarach.engine).
module Engine.Base where

import Control.Monad (foldM, unless, when)
import Data.Char (isDigit, isUpper, toLower)
import Data.List (intercalate, isPrefixOf, isSuffixOf, partition, sortOn)
import qualified Data.Map.Strict as M
import Data.Maybe (fromMaybe, isJust)
import Data.String (IsString (..))
import Core

-- | What is printed on the card besides its text.
data Header = Header { named_, manaCost, superTypes, cardTypes, subTypes, power_, toughness_, loyalty_, indicator :: String }

-- | A file of them: card, layout, and one face on each line.
headers :: String -> M.Map String (String, [Header])
headers = M.fromListWith (\(l, b) (_, a) -> (l, a ++ b)) . map (header . fields) . lines
  where
    header l = case l of
      [oid, lay, n, c, sup, ty, sub_, p, t, loy, ind] -> (oid, (lay, [Header n c sup ty sub_ p t loy ind]))
      _ -> error ("not a header: " ++ take 80 (unwords l))
    fields s = case break (== '\t') s of { (a, _ : b) -> a : fields b; (a, []) -> [a] }

data Sx = A String | L [Sx] deriving (Eq, Show)

instance IsString Sx where fromString = A

render :: Sx -> String
render = intercalate "\n" . go
  where
    go x | length (flat x) <= 100 = [flat x]
    go (A s) = [s]
    go (L (h : xs)) = let (hd, rest) = span isAtom xs in case rest of
      [] -> ["(" ++ unwords (map flat (h : hd)) ++ ")"]
      _ -> close (("(" ++ unwords (map flat (h : hd))) : map ("  " ++) (concatMap go rest))
    go (L []) = ["()"]
    isAtom (A _) = True
    isAtom _ = False
    close ls = init ls ++ [last ls ++ ")"]
    flat (A s) = s
    flat (L xs) = "(" ++ unwords (map flat xs) ++ ")"

-- | A refusal says what has no counterpart.
type C = Either String

no :: String -> Term -> C a
no what t = Left (what ++ " " ++ headOf t)

headOf :: Term -> String
headOf t = case t of
  App f _ | take 1 f == "{" -> "mana"
          | isUpper (head (f ++ "a")) -> "Name"
          | otherwise -> f
  Num _ -> "number"
  Ref _ -> "reference"
  Some _ _ k -> "some " ++ headOf k
  Every _ k -> "every " ++ headOf k
  As _ k -> headOf k
  Ability _ -> "ability"

data E = E
  { names :: Names          -- what is referred to at all
  , sub :: M.Map Var Sx     -- names that stand for something other than a binding
  , amounts :: [Var]        -- bindings that are numbers
  , gone :: M.Map Var Sx    -- bindings that have changed zones since they were named
  , goneThis, goneHost :: Maybe Sx
  , zones :: M.Map Var Sx   -- where the cards of a binding are
  , taken :: M.Map Var [Sx] -- what was chosen from among them
  , ex :: Maybe Sx          -- x
  , searching :: Bool
  , done_ :: M.Map Var Sx   -- whether something was done
  , entering_ :: Bool
  , title_ :: String
  , printed :: (String, String)
  , sets :: [Var]           -- bindings that may hold any number of objects
  , whole :: M.Map Var Sx   -- the cards revealed until one was found
  , attacker :: Maybe Sx    -- what attacks, if not this
  , only_ :: Maybe Sx       -- what the mana may be spent on
  , linked :: Maybe [Var]   -- what this card exiles is remembered; by which names
  , anyTarget :: [Var]
  , together :: Bool        -- players choose at the same time
  , resolving :: Bool       -- in what an ability does, not in what is always true
  , delayed_ :: Bool }      -- in what is done later

used :: E -> Var -> Bool
used e v = M.member v (names e)

name :: E -> Var -> String
name e v = maybe "_" (('v' :) . drop 1) (M.lookup v (names e))

ref :: E -> Var -> Sx
ref e v = fromMaybe (A (name e v)) (M.lookup v (sub e))

put :: Var -> Sx -> E -> E
put v s e = e {sub = M.insert v s (sub e)}

you_ :: Term
you_ = App "you" []

number_ :: String -> Bool
number_ s = not (null s) && all isDigit (dropWhile (== '-') s)
