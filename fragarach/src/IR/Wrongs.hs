-- | Programs with one thing in the wrong place, shared by `types` (which prints what the checker says of each) and the
-- test suite (which fails if one is accepted).
module Wrongs (wrongs) where

import qualified Core as C

-- | Programs with one thing in the wrong place. The checker must refuse each as a type error, not for want of a form.
wrongs :: [(String, C.Ability)]
wrongs =
  [ ("destroy a card in a graveyard", on (k ["card", "Creature"] [inGrave]) [does "destroy" [v]])
  , ("discard a permanent", on (k ["Creature"] []) [does "discard" [v]])
  , ("counter a permanent", on (k ["Creature"] []) [does "counterSpell" [v]])
  , ("tap a player", on (w "player") [does "tap" [v]])
  , ("destroy any target", on (C.App "or" [w "creature", w "player"]) [does "destroy" [v]])
  , ("a creature draws", on (k ["Creature"] []) [C.Act [8] v (C.App "draw" [C.Num 1])])
  , ("the controller of a player", on (w "opponent") [C.Act [8] (C.App "controllerOf" [v]) (C.App "draw" [C.Num 1])])
  , ("tap what was destroyed", on (k ["Creature"] []) [does "destroy" [v], does "tap" [v]])
  , ("power as a player", on (k ["Creature"] []) [C.Act [8] (C.App "statOf" [w "powerS", v]) (C.App "draw" [C.Num 1])])
  ]
  where
    w x = C.App x []
    k xs ys = C.App "and" (map w xs ++ ys)
    v = C.Ref [1]
    inGrave = C.App "inZone" [C.App "graveyardOf" [w "you"]]
    does f xs = C.Act [9] (w "you") (C.App f xs)
    on x b = C.Ability_ C.Spell [] [] [C.Target [1] (C.Range (C.Num 1) (Just (C.Num 1))) x] b Nothing
