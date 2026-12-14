-- | Binds the reference leaves of parsed trees (It, They, ThatOne, ThatPlayer, ...) to something said
-- before. It never guesses: a leaf is bound only when exactly one candidate fits at the nearest place.
--
-- The rules look at what a phrase denotes, never at particular wording:
--   1. Candidates are the phrases before the reference: first in its sentence, then in the earlier
--      sentences of the ability, nearest first.
--   2. A candidate fits if its sort, number and kind agree with the reference.
--   3. One fit: bound. Several, of which exactly one comes from an effect and the rest from a cause (a trigger,
--      a cost, a condition): ByRule, the effect's. Several otherwise: ambiguous. None: unbound. If the search would cross a sentence that did
--      not parse, the result is Blocked, because a candidate may be hidden there.
module Refs (Outcome (..), Result (..), candidates, resolve, resolveIn) where

import Data.List (isPrefixOf, nub)
import Tree

data Outcome = Bound | ByRule | Ambiguous | Unbound | Blocked deriving (Eq, Ord, Show)

-- | found: what the reference can mean, best first.
data Result = Result {outcome :: Outcome, place :: String, reference :: Tree, found :: [Tree]}

candidates :: Result -> [String]
candidates = map shown . found

-- | Deed: an action named by its result ("destroyed this way", "the chosen color").
data Sort = Object | Player | Offer | Number | Deed deriving (Eq, Show)

-- | Something said: its sort, whether it is plural, and the expression.
data Said = Said {sort :: Sort, plural :: Bool, said :: Tree}

-- | Was it said in a cause or in an effect? Aside: only in passing. "It" does not mean it, and "if you do" does not
-- answer it; "that creature" and "this way" still can.
data Role = Cause | Effect | Aside deriving (Eq, Show)

-- | Reference: with the mentions in the other half of a two-part statement ("as long as A, B"), whose written
-- order the tree does not record. Settled: the grammar itself says what is meant.
-- NotThis: a reference that cannot mean the given phrase (who deals damage is not who "that creature" is).
data Item = Mention Role Said | Reference Said [(Role, Said)] | Settled Said Said | NotThis Tree Said
  | Alive Said [(Role, Said)]      -- what is changed, untapped or given counters is still there: not what was just sacrificed
  | Where (Said -> Bool) Item      -- a reference that only some phrases can answer
  | NotOwn Item                    -- "its controller": not this card's, which is "you", except in a quoted ability
  | Quiet Item                     -- a reference that is not itself something said: "that card's power"

cause :: [Item] -> [Item]
cause xs = [case x of { Mention Effect m -> Mention Cause m; r -> r } | x <- xs]

refer :: Sort -> Bool -> Tree -> Item
refer o p e = Reference (Said o p e) []

-- | Let the references of one half see the mentions of the other.
seeing :: [Item] -> [Item] -> [Item]
seeing other xs = map see xs
  where see x = case x of { Reference r o -> Reference r (o ++ ms); Alive r o -> Alive r (o ++ ms); Where p y -> Where p (see y); NotOwn y -> NotOwn (see y); Quiet y -> Quiet (see y); y -> y }
        ms = [(c, m) | Mention c m <- other, sort m `elem` [Object, Player, Number]]

fun :: Tree -> (String, [Tree])
fun e = (name e, args e)

-- | The condition of a statement. "If it shares a type with a creature you control, cast it": what the condition is
-- about goes on being "it"; what it is compared with is said in passing.
condition :: Tree -> [Item]
condition c | topic = [case x of { Mention _ m | sort m == Object, not (plural m) -> Mention Aside m; _ -> x } | x <- cause (items c)]
            | otherwise = cause (items c)
  where topic = case args c of { x : _ -> name x == "It" || (name x == "StatOf" && map name (drop 1 (args x)) == ["It"]); _ -> False }

-- | What is done instead cannot use what the replaced statement would have made.
notMade :: Item -> Item
notMade x = case x of
  Reference r _ | sort r == Object -> Where p x
  Alive _ _ -> Where p x
  _ -> x
  where p m = take 6 (name (said m)) /= "Create"

-- | Counters are put on permanents, and only permanents are changed until end of turn or untapped.
permanent :: Said -> Bool
permanent m = not (any (`elem` names (said m)) ["AnySpell", "SpellOf"])

-- | "If you put a card into your hand this way": which actions can be meant. Nothing: the wording does not tell.
ways :: Tree -> Maybe (Tree -> Bool)
ways d = case name d of
  "OrDeed" -> (\fs t -> any ($ t) fs) <$> mapM ways (args d)
  f | f `elem` moving -> Just (\t -> any (\x -> name x `elem` moving && zone x `elem` [zone d, ""]) (nodes t))
    | fam : _ <- [g | g <- families, f `elem` g] -> Just (any ((`elem` fam) . name) . nodes)
    | otherwise -> Nothing
  where
    moving = words "Put PutOnto Return ReturnTo PutWithRest PutOntoRest"
    zone x = case (name x, args x) of
      (f, [_, _, z]) | f `elem` ["PutOnto", "Return"] -> place_ z
      (f, _ : z : _) | f `elem` ["Put", "ReturnTo", "PutWithRest"] -> place_ z
      _ -> ""
    place_ z = if name z `elem` words "HandOf GraveyardOf LibraryOf BottomOf TopOf BottomRandom BottomAnyOrder" then name z else "Battlefield"
    families = map words
      [ "Cast CastFree CastFrom CastFreeFrom", "Sacrifice", "Exile ExileFrom ExileTop ExileUntil ExileWith ExileZone", "Discard DiscardHand DiscardEqual"
      , "Reveal RevealTop RevealUntil RevealHand RevealFrom", "Create CreateWithAbility CreateWithBoth CreateCopy CreateCopyExcept CreateTappedCopy CreateCopyAttacking CreateAttacking"
      , "PutOn PutOnBoth", "Remove RemoveAmong", "LoseAnyLife LoseLife LoseHalf" ]

singular, plurals, oneCard, players, counted :: [String]
singular = words "Self SelfOr Target AnotherTarget UpToOneTarget UpToOne A Another EachOf Enchanted Equipped UpToOneOther OneOrOne NthOf RevealUntil ExileUntil Additional YourChoiceOf YourCommander AnAbilityOf TopOfGraveyard"
plurals = words "All Plural Targets UpToTargets UpTo Some AtLeast AnyNumber AnyNumberTargets OneOrTwoTargetsOf SelfAndOthers SelfAndTarget SelfAndOtherTarget TargetBoth AtMost Exactly MoreThan OneAndOne SelfAndAtLeast TheOnes MoreOf OneToThreeTargetsOf AndAll AndEachOther"
oneCard = words "ExileTop LookAtTop RevealTop"
players = words "EachPlayer EachOpponent TargetPlayer TargetOpponent AnOpponent APlayer DefendingPlayer EnchantedPlayer EachOtherPlayer AnOpponentChosen APlayerChosen AnyPlayer OneOfOpponents YourTeam"
-- | Counters are counted like objects, but "it" and "them" do not mean them.
counted = words "Counters AnyCounters CardTypesAmong BasicTypesAmong ColorsAmong ColorsSpent TimesKicked DamagePrevented"

-- | Mentions and references in the order they are said. A quoted ability is a scope of its own.
items :: Tree -> [Item]
items e = own e ++ [Mention Effect (Said Deed False e) | fst (fun e) `elem` concatMap snd deeds]

-- | References to the result of an action, and the actions that can have produced it.
deeds :: [(String, [String])]
deeds =
  [ ("DestroyedP", ["Destroy"]), ("ExiledP", exiling), ("TheExiled", exiling), ("SacrificedP", ["Sacrifice"])
  , ("DiscardedP", words "Discard DiscardHand DiscardEqual"), ("RevealedP", words "Reveal RevealTop RevealUntil RevealHand RevealFrom")
  , ("MilledP", words "Mill MillHalf"), ("ReturnedP", words "Return ReturnTo"), ("TappedP", ["Tap"]), ("TheChosen", ["ChooseTarget"])
  , ("TheSacrificed", ["Sacrifice"]), ("TheDiscarded", words "Discard"), ("TheRevealed", words "Reveal RevealTop RevealUntil RevealHand RevealFrom")
  , ("TheRest", pool), ("PutWithRest", pool), ("TheCopy", words "Copy CreateCopy CopyExcept CreateCopyExcept CreateTappedCopy")
  , ("CounteredP", ["CounterSpell"]), ("RemovedP", words "Remove RemoveAmong"), ("CreatedP", creating), ("CastP", words "Cast CastFree CastFrom CastFreeFrom")
  , ("DrawnP", words "Draw"), ("DamagedP", dealing), ("DamageThisWay", dealing), ("LifeLostThisWay", words "LoseLife LoseHalf")
  , ("DamagePrevented", words "PreventTo PreventToYou PreventBy PreventNext PreventThat NextTimePrevent PreventSome PreventAlways PreventToAndBy PreventToAndByNow")
  , ("Otherwise", words "If IfAnd IfThen IfWhere AsLongAs"), ("ChooseFrom", ["RevealHand"]), ("SearchedThisWay", words "Search SearchBoth SearchOf")
  , ("InsteadIf", words "Do May MayDuring Static ThisTurnly Deal DealEach DealDivided EntersTapped EntersWith EntersWithEach EntersTappedWith PlayerHas Gains Fights PreventTo PreventNext DealTwo Occurs")
  , ("OfChosenType", words "ACreatureType ACardType"), ("OfChosenColor", ["AColor"]), ("OfTheChosenColor", ["AColor"]) ]
  where pool = words "LookAtTop RevealTop RevealUntil ExileUntil ExileTop RevealHand"   -- what "the rest" is left of
        exiling = words "Exile ExileFrom ExileTop ExileUntil ExileUntilLeaves ExileWith ExileZone"
        creating = words "Create CreateWithAbility CreateWithBoth CreateCopy CreateCopyExcept CreateTappedCopy CreateCopyAttacking CreateAttacking"
        dealing = words "Deal DealEach DealDivided DealTwo"

-- | These are often set up by another ability of the card (607, linked abilities).
linked :: [String]
linked = words "TheSacrificed TheDiscarded TheExiled TheChosen OfChosenType OfChosenColor OfTheChosenColor"

own :: Tree -> [Item]
own e = case fun e of
  ("ThisWay", [k, d]) | "Other" `notElem` names k -> items k ++ [refer Deed False d]
  ("DoneNow", [o, d]) -> items o ++ [refer Deed False d]
  -- "the exiled cards": what was exiled
  ("TheMany", [d, k]) -> items k ++ [refer Deed False (fromElsewhere d), Mention Effect (Said Object True e)]
  ("TheRestOf", [d]) -> [refer Deed False (fromElsewhere d), Mention Effect (Said Object True e)]
  -- "cards they revealed this way" points at a result; "cards you've drawn this turn" only says what happened
  ("DoneBy", [k, p, d, w]) | name w == "ThisWayW" -> items k ++ items p ++ [refer Deed False d]
                           | otherwise -> items k ++ items p ++ items w
  -- "its controller sacrifices it, then that player ...": the controller is someone said
  -- this card's own controller is called "you"
  ("ControllerOf", [o]) | name o == "It" -> map NotOwn (items o) ++ [Mention Effect (Said Player False e)]
  (f, [o]) | f `elem` ["ControllerOf", "OwnerOf"] -> items o ++ [Mention Effect (Said Player False e)]
  ("DamageThisWay", _) -> [refer Deed False e]
  ("LifeLostThisWay", _) -> [refer Deed False e]
  ("DamagePrevented", _) -> [refer Deed False e]
  ("ThisWayW", _) -> [refer Offer False e]
  ("OnThisWay", [x]) -> items x ++ [refer Offer False e {args = case args x of { [_, d] | name x == "Acts" -> [d]; _ -> [] }}]
  -- "two of those cards": of all of them, and from here on these two can be meant
  (f, n : _) | f `elem` ["OfThose", "UpToOfThose", "OfThem"] -> items n ++ [refer Object True e, Mention Effect (Said Object (map name (nodes n) /= ["Lit", "1"]) e)]
  ("Both", _) -> [refer Object True e]
  ("DoubleThat", _) -> [refer Number False e]
  ("IfAnd", [c, s, r]) -> seeing (cause (items s)) (condition c) ++ items s ++ items r
  ("IfThen", [c, s, r]) -> seeing (cause (items s)) (condition c) ++ items s ++ items r
  ("IfWhere", [c, s, q]) -> seeing (cause (items s)) (condition c) ++ items s ++ items q
  ("StatOf", [_, o]) | name o == "ThatOne" -> map Quiet (items o)
  -- the spell or ability that does the targeting: only "that spell or ability" means it
  (f, xs) | f `elem` ["BecomesTarget", "BecomesTargetOf"] -> concatMap items xs ++ [Mention Aside (Said Object False (Tree (path e ++ [-1]) "TheTargeting" []))]
  -- "all other cards revealed this way": other than the card just spoken of
  ("ThisWay", [k, d]) | o : _ <- [x | x <- nodes k, name x == "Other"] -> items k ++ [Quiet (refer Object False (Tree (path o) "ThatOne" [Tree (path o) "AnyCard" []])), refer Deed False d]
  ("ExiledWithSelf", [k]) | o : _ <- [x | x <- nodes k, name x == "Other"] -> items k ++ [Quiet (refer Object False (Tree (path o) "ThatOne" [Tree (path o) "AnyCard" []]))]
  -- nothing blocks itself
  (_, [a, p]) | name p == "BlocksIfAble" -> items a ++ concatMap (apart a) (args p)
  -- "if you sacrificed an Angel this way": it may have been the cost
  ("ActCost", [d]) -> items d ++ [Mention Aside (Said Offer True d)]
  -- "for each creature exiled this way, its controller ...": the one whose turn it is
  ("ForEachThing", [k, c]) -> items k ++ [Mention Cause (Said Object False e {args = [k]})] ++ items c
  (f, w : xs) | f `elem` words "NextTime PreventThat NextTimePrevent PreventSome ThisTurnWhenever" -> cause (items w) ++ concatMap items xs
  ("DealTwo", src : rest) -> items src ++ concatMap (other src) rest
  ("MayAnd", [p, a, b]) -> items p ++ [Mention Effect (Said Offer False e)] ++ items a ++ items b
  ("AdditionalCostMay", [d]) -> Mention Effect (Said Offer False e) : items d
  ("OfChosenType", [k]) -> items k ++ [refer Deed False e]
  ("OfChosenColor", [k]) -> items k ++ [refer Deed False e]
  ("OfTheChosenColor", _) -> [refer Deed False e]
  ("TheChosen", _) -> [refer Deed False e, Mention Effect (Said Object False e)]
  ("TheExiled", _) -> [refer Deed False e, Mention Effect (Said Object False e)]
  ("MayDuring", [_, p, d]) -> items p ++ [Mention Effect (Said Offer False e)] ++ items d
  ("ForAsLongAs", [c, s]) -> halves c s
  -- "instead" replaces the statement before it; "otherwise" answers the condition before it
  ("InsteadIf", [c, s]) -> refer Deed False e : map notMade (seeing (cause (items s)) (condition c) ++ items s)
  ("Otherwise", [s]) -> refer Deed False e : items s
  ("SearchedThisWay", _) -> [refer Deed False e]
  ("TheSacrificed", _) -> [refer Deed False e, Mention Effect (Said Object False e)]
  ("TheDiscarded", _) -> [refer Deed False e, Mention Effect (Said Object False e)]
  ("TheRevealed", _) -> [refer Deed False e, Mention Effect (Said Object False e)]
  -- "toughness greater than its power": its own. "power less than its power" cannot be, so it stays a reference.
  ("Compared", [k, st, _, q]) | stat st /= stat q -> items k ++ [case i of { Reference x _ | fst (fun (said x)) == "It" -> Settled x (Said Object False k); _ -> i } | i <- items q]
  -- "it deals damage equal to its power to target creature": the power of what deals it
  ("Deal", [src, q, d]) | fst (fun q) == "MuchEqual", "It" `elem` names q -> items src ++ items q ++ other src d
                        | fst (fun q) == "MuchEqual" -> items src ++ other src d ++ other src q   -- "to defending player equal to the artifacts they control"
  ("Deal", src : rest) -> items src ++ concatMap (other src) rest ++ [Mention Effect (Said Number False e) | not (hasThatMuch e)]
  -- nothing is attached to itself or fights itself
  (f, [a, b]) | f `elem` ["Attach", "Fights"] -> items a ++ apart a b
  ("ChooseSome", _) -> [refer Object True e]
  ("TheRest", _) -> [refer Deed False e, Mention Effect (Said Object True e)]
  ("TheCopy", _) -> [refer Deed False e, Mention Effect (Said Object False e)]
  ("PutWithRest", o : zs) -> items o ++ [refer Deed False e] ++ concatMap items zs
  ("ChooseFrom", [o]) -> items o ++ [refer Deed False e]
  ("AsEntersMay", [d]) -> [Mention Cause (Said Object False self), Mention Effect (Said Offer False e)] ++ items d
  ("DealEach", src : rest) -> items src ++ concatMap (other src) rest ++ [Mention Effect (Said Number False e) | not (hasThatMuch e)]
  ("Replace", [w, c]) -> cause (items w) ++ items c
  (f, o : xs) | f `elem` words "ThisTurnly UntilYourNextTurn Untap", name o == "It", f == "Untap" || "Gets" `elem` concatMap names xs -> Where permanent (Alive (Said Object False o) []) : concatMap items xs
              | f `elem` words "ThisTurnly UntilYourNextTurn Static Gains", name o == "It" -> Alive (Said Object False o) [] : concatMap items xs
  ("PutOn", [c, o]) | name o == "It" -> items c ++ [Where permanent (Alive (Said Object False o) [])]
  -- how often comes before what: "a token for each counter on it" does not mean the token
  ("ForEach", [d, k]) -> [i | i <- items k, not (mention i)] ++ items d ++ filter mention (items k)
  ("YouDo", _) -> [refer Offer False e]
  ("MayHave", [p, d]) -> items p ++ [Mention Effect (Said Offer False e)] ++ items d
  ("PlayerDoes", [p]) -> items p ++ [refer Offer False e]
  ("PlayerDoesnt", [p]) -> items p ++ [refer Offer False e]
  -- "if a creature died this turn", "if you control a Swamp": there was one, but it is not said which
  (f, [p, d, w]) | f `elem` ["Did", "DidNot"], name w == "ThisWayW", args w /= [d] -> own e {args = [p, d, w {args = [d]}]}
  (f, xs) | f `elem` words "Happened Did DidNot ThereAre HasThings Controls" ->
              [i | i <- concatMap items xs, case i of { Mention _ m -> sort m /= Object || fst (fun (said m)) `elem` words "Self Enchanted Equipped Target"; _ -> True }]
  -- "put an Aura card onto the battlefield attached to it": not to the Aura
  (f, o : zs) | f `elem` words "Return ReturnTo Put PutOnto", any (any ((== "AttachedIn") . name) . nodes) zs ->
              items o ++ [case i of { Reference x [] | name (said x) `elem` ["It", "ThatOne"] -> NotThis o x; _ -> i } | z <- zs, i <- items z]
  -- "return it to its owner's hand": the owner of what is moved
  (f, o : zs) | f `elem` words "Return ReturnTo Put PutOnto ShuffleInto", any owned zs ->
              items o ++ concatMap (if pronoun o then again o else settled o) zs
  ("HasAbility", _) -> []
  ("HasBoth", _) -> []
  ("HasTwo", _) -> []
  ("GetEmblem", _) -> []
  ("It", _) -> [refer Object False e]
  ("They", _) -> [refer Object True e]
  ("ThatOne", _) -> [refer Object False e]
  ("Those", _) -> [refer Object True e]
  ("ThatPlayer", _) -> [refer Player False e]
  ("TheyPlayer", _) -> [refer Player False e]
  ("ThatMuch", _) -> [refer Number False e]
  ("YouDont", _) -> [refer Offer False e]
  ("DoneSo", _) -> [refer Offer False e]
  -- said after its clause, although it comes first in the tree
  ("Unless", [c, s]) -> items s ++ items c
  ("UnlessDo", [p, d, s]) -> items s ++ items p ++ [Mention Effect (Said Offer False e)] ++ items d
  ("AsLongAs", [c, s]) -> halves c s
  ("Triggered", [t, s]) -> cause (items t) ++ items s
  ("TriggeredIf", [t, c, s]) -> cause (items t ++ items c) ++ items s
  ("Activated", [c, s]) -> cause (items c) ++ items s
  ("If", [c, s]) -> seeing (cause (items s)) (condition c) ++ items s
  ("May", [p, d]) -> items p ++ [Mention Effect (Said Offer False e)] ++ items d
  ("Do", [p, d]) -> items p ++ [Mention Effect (Said Offer True e)] ++ items d   -- an order, not an offer
  ("Create", [n, t]) -> items n ++ items t ++ [Mention Effect (Said Object (many n) e)]
  (f, n : xs) | f `elem` words "CreateCopyExcept CreateTappedCopy CreateAttacking" -> items n ++ concatMap items xs ++ [Mention Effect (Said Object (many n) e)]
  ("CreateWithBoth", [n, t, _, _]) -> items n ++ items t ++ [Mention Effect (Said Object (many n) e)]
  ("CreateWithAbility", [n, t, _]) -> items n ++ items t ++ [Mention Effect (Said Object (many n) e)]
  ("CreateCopyAttacking", [n, o]) -> items n ++ items o ++ [Mention Effect (Said Object (many n) e)]
  ("CreateCopy", [n, o]) -> items n ++ items o ++ [Mention Effect (Said Object (many n) e)]
  ("EachPlayers", _) -> [Mention Effect (Said Player False e)]
  ("EachOpponents", _) -> [Mention Effect (Said Player False e)]
  (f, xs)
    | "Among" `elem` map (fst . fun) xs -> concatMap items ([x | x <- xs, fst (fun x) == "Among"] ++ [x | x <- xs, fst (fun x) /= "Among"])
    -- a phrase is mentioned after its parts: nothing inside it can refer to it
    | f `elem` singular ++ plurals, any isCounted xs -> concatMap items xs ++ [Mention Effect (Said Number False e) | not (hasThatMuch e)]
    | f `elem` singular -> concatMap items xs ++ [Mention Effect (Said Object False e)]
    | f `elem` uncounted -> concatMap items xs ++ [Mention Effect (Said Object True e), Mention Effect (Said Number False e)]
    | f `elem` plurals -> concatMap items xs ++ [Mention Effect (Said Object True e)]
    | f == "Mill", n : _ <- xs, many n -> Mention Effect (Said Object True e) : concatMap items xs
    | f `elem` oneCard, n : _ <- xs -> Mention Effect (Said Object (many n) e) : concatMap items xs
    | f `elem` players -> [Mention Effect (Said Player False e)]
    | f `elem` ["DealsDamage", "DealsCombatDamage", "IsDealtDamage", "DealsAny", "DealsNoncombat", "DamageWould", "DamageWouldNow", "GainAtLeast", "LoseAtLeast", "GainAnyLife", "LoseAnyLife", "Many", "GainLife", "LoseLife", "PayLife"] ->
        concatMap items xs ++ [Mention Effect (Said Number False e) | not (hasThatMuch e)]
    | otherwise -> concatMap items xs
  where
    -- the recipient itself, not something inside it: "deals damage to its controller" may well mean the source
    other src x = case fun x of
      ("ToObjects", [o]) -> apart src o
      _ -> items x
    apart src o = if fst (fun o) `elem` ["It", "ThatOne"] then [NotThis src (Said Object False o)] else items o
    halves c x = seeing (items c) (items x) ++ items c
    uncounted = words "AtLeast AnyNumber AnyNumberTargets"     -- "that many" can refer to how many there were
    owned z = "OwnerOf" `elem` names z
    pronoun o = fst (fun o) `elem` words "It They ThatOne Those"
    settled o z = [case i of { Reference x _ | owned z, fst (fun (said x)) `elem` ["It", "They"] -> Settled x (Said Object False o); _ -> i } | i <- items z]
    again o z = concat [case i of { Reference x _ | owned z, fst (fun (said x)) `elem` ["It", "They"] -> [Reference (Said (sort x) (fst (fun o) `elem` ["They", "Those"]) (o {path = path (said x)})) []]; _ -> [i] } | i <- items z]
    isCounted x = case fun x of
      (g, y : _) -> g `elem` counted || isCounted y
      (g, _) -> g `elem` counted
    mention i = case i of { Mention _ _ -> True; _ -> False }
    -- "the exiled cards" may have been exiled by another ability, as "the exiled card" may
    fromElsewhere d = case lookup (name d) [("ExiledP", "TheExiled"), ("SacrificedP", "TheSacrificed"), ("DiscardedP", "TheDiscarded"), ("RevealedP", "TheRevealed")] of { Just f -> d {name = f}; _ -> d }
    stat x = case fun x of { ("StatOf", y : _) -> fst (fun y); (g, _) -> g }
    self = Tree [] "Self" []
    many n = fst (fun n) /= "Single"
    hasThatMuch x = let (f, xs) = fun x in f == "ThatMuch" || any hasThatMuch xs

names :: Tree -> [String]
names e = let (f, xs) = fun e in f : concatMap names xs

-- | Does a mention fit a reference? Sort and number first, then the kind named by "that creature".
fits :: Said -> Said -> Bool
fits r m
  | sort r /= sort m = False
  | sort r == Deed = maybe False (fst (fun (said m)) `elem`) (lookup (fst (fun (said r))) deeds)
  | sort r == Player = not (target == "EachOtherPlayer" && fst (fun (said r)) == "ThatPlayer")   -- the others are not that one
  | sort r /= Object = True
  | target == "Mill" && fst (fun (said r)) `notElem` words "They Those OfThose UpToOfThose" = False
  -- "put two of them ..., otherwise put one of them": both times of all of them
  | target `elem` picks && name (said r) `elem` picks = False
  | target == "TheTargeting" = "SpellOrAbility" `elem` names (said r) || name (said r) == "It"     -- "it" once "that spell or ability" was said
  | otherwise = number && kind
  where
    number = plural r == plural m || plural r && target == "EachOf"     -- each creature ... those creatures
    target = head' (names (said m))
    picks = words "OfThose UpToOfThose OfThem"
    kind = case fun (said r) of
      (f, [noun]) | f `elem` ["ThatOne", "Those", "Both"] -> all agrees (wanted noun)
      (f, [_, noun]) | f `elem` ["OfThose", "UpToOfThose"] -> all agrees (wanted noun)
      _ -> True
    wanted noun = [n | n <- names noun, take 5 n == "type_" || take 4 n == "sub_" || n `elem` words "Permanent AnyCard AnySpell AnyToken CardOf SpellOf TokenOf ActivatedAbility TriggeredAbility AnyAbility SpellOrAbility SpellOrPermanent Source CommanderN"]
    ns = names (said m)
    agrees w
      | w `elem` ["AnyCard", "CardOf"] = target /= "Self" && take 6 target /= "Create"      -- what left the battlefield is a card, a token is not
      | w `elem` ["AnySpell", "SpellOf"] = any (`elem` ns) ["AnySpell", "SpellOf"]
      | w `elem` ["AnyToken", "TokenOf"] = any (`elem` ns) ["AnyToken", "TokenOf", "CreateCopy", "CreateCopyAttacking", "CreateWithAbility", "Create", "CreateWithBoth", "CreateCopyExcept", "CreateTappedCopy", "CreateAttacking", "CreateEqual"]
      | w == "Permanent" = target /= "Self" && not (any (`elem` ns) ["AnySpell", "SpellOf"])
      | otherwise = w `elem` ns || (take 5 w == "type_" && target /= "Self" && any ((== "sub_") . take 4) ns && not (any ((== "type_") . take 5) ns))
    head' xs = case xs of { x : _ -> x; [] -> "" }

-- | The references of the abilities of one card face: each ability is its sentences in order (Nothing: not
-- parsed). Linked references that find nothing in their ability look at the other abilities of the face.
resolve :: [[Maybe Tree]] -> [[[Result]]]
resolve = resolveIn False

-- | The same for what stands in quotation marks: True.
resolveIn :: Bool -> [[Maybe Tree]] -> [[[Result]]]
resolveIn quote abilities = [go (concat (take n abilities ++ drop (n + 1) abilities)) [] a | (n, a) <- zip [0 ..] abilities]
  where
    go _ _ [] = []
    go others past (Nothing : rest) = [] : go others (Nothing : past) rest
    go others past (Just e : rest) = map (elsewhere others) found : go others (Just (offers e heard) : past) rest
      where (found, heard) = sentence past [] (items e)
    -- "If you do, A. If you don't, B.": A is a consequence of the offer, not a new one to refer to.
    offers e ms = [(if answers && sort m == Offer && plural m then Aside else o, m)
                  | let answers = not (null [() | Reference x _ <- items e, sort x == Offer]), (o, m) <- ms]
    mentions e = offers e (reverse [(o, m) | Mention o m <- items e])

    elsewhere others (r, res)
      | outcome res `elem` [Unbound, Blocked], fst (fun (said r)) `elem` linked =
          case distinct r (concatMap (maybe [] mentions) others) of
            [] | any (== Nothing) (map (fmap (const ())) others) -> Result Blocked "behind an unparsed sentence" (text r) []
               | otherwise -> res
            cs -> judge r "another ability" cs
      | otherwise = res

    -- the references of a sentence, and everything it mentions, last first
    sentence _ before [] = ([], before)
    sentence past before (x : xs) = case x of
      Mention o m -> sentence past ((o, m) : before) xs
      Settled r m -> (r, Result Bound "same phrase" (text r) [text m]) `and'` sentence past before xs
      Alive r other -> let res = beside r other (find r (filter (there . said . snd) before) (map (fmap (filter (there . said . snd))) past)) in (r, res) `and'` sentence past (again r res before) xs
      Where p y | (found, _) <- sentence (map (fmap (filter (p . snd))) past) (filter (p . snd) before) [y] ->
        let (rest, b) = sentence past (foldl (\z (r, res) -> again r res z) before found) xs in (found ++ rest, b)
      NotOwn y -> sentence past before ((if quote then y else Where ((/= "Self") . name . said) y) : xs)
      Quiet y | (found, _) <- sentence past before [y] -> let (rest, b) = sentence past before xs in (found ++ rest, b)
      NotThis e r -> let res = find r (without e before) past in (r, res) `and'` sentence past (again r res before) xs
      Reference r other -> let res = beside r other (find r before past) in (r, res) `and'` sentence past (again r res before) xs
    and' y (ys, b) = (y : ys, b)
    there o = name o == "Self" || path o `notElem` gone
    gone = [path o | a <- abilities, Just e <- a, t <- nodes e, name t == "Sacrifice", o <- args t]
    without e = filter ((/= e) . said . snd)

    -- "that creature" is itself something said: what it means, or the phrase as such if that is not known
    again r res before
      | fst (fun (said r)) `notElem` ["ThatOne", "Those"] = before
      | outcome res `elem` [Bound, ByRule], e : _ <- found res = (Effect, r {said = e}) : before
      | otherwise = (Effect, r) : before

    beside r o res
              | null (distinct r o) = res
              | outcome res == Unbound = judge r "other half of the sentence" (distinct r o)
              -- an "as long as" half may have been written first, and then it is as near as anything
              | place res == "earlier sentence", any ((== Effect) . fst) o =
                  judge r "earlier sentence or other half" (nub ([(Effect, c) | c <- found res] ++ distinct r o))
              | otherwise = res

    -- "that card": something called a card, however far back, before something on the battlefield that is near
    find r before past
      | name (said r) == "ThatOne", any (`elem` names (said r)) ["AnyCard", "CardOf"], outcome card `elem` [Bound, ByRule] = card
      | otherwise = nearest r before past
      where card = nearest r (filter called before) (map (fmap (filter called)) past)
            called (_, m) = sort m == Object && any (`elem` names (said m)) (words "AnyCard CardOf" ++ oneCard)
    nearest r before past = case distinct r before of
      [] -> earlier r past
      cs -> judge r "same sentence" cs
    earlier r [] = Result Unbound "none" (text r) []
    earlier r (Nothing : _) = Result Blocked "behind an unparsed sentence" (text r) []
    earlier r (Just ms : more) = case distinct r ms of
      [] -> earlier r more
      cs -> judge r "earlier sentence" cs
    -- an offer to you, or to someone else: "if they do" cannot mean what you did
    yours e = case fun e of
      (f, p : _) | f `elem` ["May", "Do", "UnlessDo"] -> fst (fun p) == "YouP"
      ("MayDuring", [_, p, _]) -> fst (fun p) == "YouP"
      _ -> True
    -- "if you do" picks up the last offer, or without one the last order
    distinct r ms
      | sort r == Offer, name (said r) `elem` ["ThisWayW", "OnThisWay"], [d] <- args (said r), Just done <- ways d =
          take 1 [(o, text m) | (o, m) <- ms, sort m == Offer, done (said m)]
      | sort r == Offer = let mine = [(o, m) | (o, m) <- ms, sort m == Offer, o /= Aside, yours (said m) == (fst (fun (said r)) `notElem` ["PlayerDoes", "PlayerDoesnt"])]
                          in take 1 ([(o, text m) | (o, m) <- mine, not (plural m)] ++ [(o, text m) | (o, m) <- mine])
      | otherwise = merge (cards (nub [(o, text m) | (o, m) <- ms, fits r m, o /= Aside || name (said r) /= "It"]))
      where
        -- "that card": something called a card, if there is one
        cards cs | name (said r) == "ThatOne", any (`elem` names (said r)) ["AnyCard", "CardOf"], called@(_ : _) <- filter (isCard . snd) cs = called
                 | otherwise = cs
        isCard t = any (`elem` names t) (words "AnyCard CardOf" ++ oneCard)
    -- the same phrase in a cause and in the effect is one candidate
    merge cs = [c | c@(o, t) <- cs, o == Effect || (Effect, t) `notElem` cs]
    -- pointing at "that creature" settles nothing while "that creature" itself is open
    judge r p cs = case pick r p cs of
      res | outcome res `elem` [Bound, ByRule], t : _ <- found res, name t `elem` ["ThatOne", "Those"] ->
              Result Blocked "same as an unsettled phrase" (text r) [t]
          | otherwise -> res
    -- "a card with the same name as that creature ... it": the card; what only describes it stands back
    pick r p cs | length cs > 1, [c] <- [c | (_, c) <- cs, name c /= "ForEachThing", all (\(_, d) -> path c `isPrefixOf` path d) cs] = Result ByRule p (text r) (c : [d | (_, d) <- cs, d /= c])
    pick r p cs = case (cs, [t | (Effect, t) <- cs]) of
      ([(_, t)], _) -> Result Bound p (text r) [t]
      (_, [t]) -> Result ByRule p (text r) (t : [c | (Cause, c) <- cs])
      _ -> Result Ambiguous p (text r) (map snd cs)
    text = said
