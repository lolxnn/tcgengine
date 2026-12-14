-- | The test suite: laws that need no card data, so that they also run on a clean machine.
--   1. Programs wrong on purpose (`Wrongs.hs`) are never accepted.
--   2. IR files: a card read, checked, written and read again is the same card.
--   3. IR files damaged on purpose are refused, each for its own reason.
--   A card with an `unread` ability (plan, phase 5) goes round like any other.
-- The cards below were drawn at random from `work` (seed 12, cards of at most seven lines); they illustrate the forms, they are not targets.
module Main (main) where

import Control.Monad (unless)
import Data.List (isInfixOf)
import System.Exit (exitFailure)
import IrCheck (check)
import Sexp
import Typed (holes, typed)
import Wrongs (wrongs)

main :: IO ()
main = do
  let results = concat [map wrong wrongs, map roundTrip fixtures, map damaged damages]
      failed = [m | Left m <- results]
  mapM_ (putStrLn . ("FAIL " ++)) failed
  putStrLn (show (length results - length failed) ++ " of " ++ show (length results) ++ " laws hold")
  unless (null failed) exitFailure

type Law = Either String ()

-- | Refused: a type error, or (for the one case noted in report 8) a hole. Never accepted.
wrong :: (String, a) -> Law
wrong (w, _) | (w', a) : _ <- [x | x@(n, _) <- wrongs, n == w] = case typed a of
  Left _ -> Right ()
  Right (_, e) | not (null (holes e)) -> Right ()
               | otherwise -> Left ("wrong on purpose, accepted: " ++ w')
wrong (w, _) = Left ("no such program: " ++ w)

roundTrip :: String -> Law
roundTrip s = case readCards s of
  [Right e] -> case check e of
    Left m -> Left ("does not check: " ++ m)
    Right _ -> let s' = writeCard (title_ e) (oracle_ e) (faces_ e) in case readCards s' of
      [Right e'] | writeCard (title_ e') (oracle_ e') (faces_ e') == s' -> Right ()
      _ -> Left ("not the same after writing and reading again:\n" ++ s')
  r -> Left ("not read: " ++ concat [m | Left m <- r])

-- | A damaged card and a part of the reason it must be refused for.
damaged :: (String, String, String) -> Law
damaged (what, s, reason) = case concatMap (either pure (either pure (const []) . check)) (readCards s) of
  [] -> Left ("damaged on purpose, accepted: " ++ what)
  ms | any (reason `isInfixOf`) ms -> Right ()
     | otherwise -> Left ("damaged on purpose (" ++ what ++ "), refused for another reason: " ++ unwords ms)

fixtures :: [String]
fixtures = [blast, swathcutter, ogre, arbor, sparrow, devils]

blast, swathcutter, ogre, arbor, sparrow, devils :: String
-- an ability that could not be read, between two that were (from a random sample of work, seed 13)
devils = "(card \"Impetuous Devils\"\n  (oracle-id \"01add64a-205d-4c0e-a393-89e7a1a0ea44\")\n  (keyword trample)\n  (keyword haste)\n  (unread parse\n    (\"not parsed: when ~ attacks , up to # 1 target creature defending player controls blocks it this combat if able .\")\n    \"when ~ attacks , up to # 1 target creature defending player controls blocks it this combat if able .\")\n  (triggered (at-beginning (step-of the end-step)) (by you (sacrifice this))))"
blast = "(card \"Neutralizing Blast\"\n  (oracle-id \"e42ca67d-c9c3-499a-a7b7-63dc2dafdeab\")\n  (spell (target v1 1 (and multicolored spell)) (by you (counter-spell v1))))"
sparrow = "(card \"Colorful Feiyi Sparrow\"\n  (oracle-id \"82657b8b-de2d-46ab-ab56-e2790e326d95\")\n  (keyword flying))"
swathcutter = "(card \"Swathcutter Giant\"\n  (oracle-id \"fc16a2ce-a570-454f-8498-f9c604c0d68b\")\n  (keyword vigilance)\n  (triggered (attacks this)\n    (deal this 1 (every _ (and Creature (controlled-by defending-player))))))"
ogre = "(card \"Hulking Ogre\"\n  (oracle-id \"a95aa9ba-fa61-4a3d-a493-1ea790bd20ad\")\n  (static (lasting always this cant-block)))"
arbor = "(card \"Arbor Elf\"\n  (oracle-id \"4567a528-75f0-4ea6-b927-3a500caf76ac\")\n  (activated\n    (cost (by you tap-self))\n    (target v1 1 Forest)\n    (by you (untap v1))))"

damages :: [(String, String, String)]
damages =
  [ ("a lost bracket", init blast, "never closed")
  , ("a bracket too many", blast ++ ")", "too many")
  , ("an unknown word", replace "counter-spell" "counter-spel" blast, "no such word")
  , ("a name not defined", replace "(untap v1)" "(untap v2)" arbor, "not defined")
  , ("a name defined twice", replace "(target v1 1 Forest)" "(target v1 1 Forest) (target v1 1 Forest)" arbor, "defined twice")
  , ("a permanent where a spell belongs", replace "(and multicolored spell)" "Creature" blast, "where a Spell belongs")
  , ("a player where an object belongs", replace "(target v1 1 Forest)" "(target v1 1 player)" arbor, "player where an object")
  , ("a misspelt keyword", replace "flying" "flyng" sparrow, "no such word")
  , ("a misspelt subtype", replace "Forest" "Forrest" arbor, "no such word")
  , ("a keyword action as a keyword", replace "flying" "scry" sparrow, "no such word")
  , ("a mana symbol that does not exist", replace "{3}" "{Z}" (replace "tap-self" "(pay-mana {3})" arbor), "no such word")
  , ("an unread ability at a stage that does not exist", replace "unread parse" "unread parsing" devils, "not an ability")
  ]

replace :: String -> String -> String -> String
replace old new s = case s of
  [] -> []
  _ | take (length old) s == old -> new ++ drop (length old) s
  c : r -> c : replace old new r
