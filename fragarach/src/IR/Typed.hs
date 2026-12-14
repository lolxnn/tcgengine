{-# LANGUAGE DataKinds, GADTs, FlexibleContexts, TemplateHaskell #-}
-- | Between the core language and the typed IR, described once for both directions. `typed` is the type checker: it gives an
-- IR ability, with a hole for each word that has no form yet, or says what does not fit where. `plain` goes back.
-- `norm` (Wording.hs) removes the differences of wording that the IR does not hold. The law: plain (typed p) = norm p.
module Typed (typed, plain, norm, Env (..), Places (..)) where

import Control.Monad.State.Strict hiding (State)
import Data.Char (isDigit, isLower, isUpper, toLower, toUpper)
import Data.List (partition)
import qualified Data.Map.Strict as M
import qualified Data.Set as S
import qualified Names
import Data.Maybe (fromMaybe, isNothing)
import qualified Core as C
import Core (Term (App, Num, Ref))
import IR
import Invertible
import Prism
import Wording (norm)

concat <$> mapM prisms [''Thing, ''Player, ''Recipient, ''Kind, ''Number, ''CounterKind, ''Zone, ''Entering, ''Window, ''Duration, ''Event, ''Condition, ''Keyword, ''ManaMade, ''Act, ''Fact, ''Among, ''Change, ''Subject, ''Limit]

-- Words of the enumerations, in the order of their constructors ----------------------------------------------

instance Word_ Stat where names _ = "powerS toughnessS manaValueS"
instance Word_ Order where names _ = "lessThan atMostC equalTo atLeastC greaterThan"
instance Word_ Status where names _ = "card spell permanent token nontoken player opponent tapped untapped attacking blocking attackingOrBlocking white blue black red green colorless multicolored historic faceDown ofTheirChoice source spellOrAbility enchantedA equippedA commander creature planeswalker battle inHand ofYourChoice modifiedA exiledWithSelf preparedA goadedA commanderN yourCommander spellOrPermanent singleTarget differentlyNamed activatedAbility triggeredAbility anyAbility"
instance Word_ Trait where names _ = "nameT colorT creatureTypeT cardTypeT basicTypeT powerT toughnessT manaValueT"
instance Word_ Choosable where names _ = "aColor aCreatureType aCardType aPlayerChosen anOpponentChosen"
instance Word_ Done where names _ = "destroyedP exiledP sacrificedP discardedP revealedP milledP returnedP tappedP removedP damagedP counteredP castP drawnP createdP"
instance Word_ Phase where names _ = "upkeep endStep drawStep untapStep combat firstMain secondMain mainPhase"
instance Word_ Whose where names _ = "your each theNext yourNext nextTurns eachOpponents eachPlayers enchantedPlayers the"
instance Word_ Happening where names _ = "enters dies attacks blocks leavesBattlefield becomesTapped becomesUntapped becomesBlocked turnedFaceUp isDealtDamage becomesTarget attacksAlone attacksUnblocked attacksSaddled mutates becomesMonstrous tappedForMana entersUntapped"
instance Word_ Meeting where names _ = "blocksThat becomesBlockedBy blocksOrIsBlockedBy exploits"
instance Word_ Damage where names _ = "anyDamage combatDamage noncombatDamage"
instance Word_ State where names _ = "yourTurn notYourTurn citysBlessing flipWon flipLost youAreMonarch tributeUnpaid"
instance Word_ Deed where names _ = "becomeMonarch takeExtraTurn temptedByRing flipCoin commitCrime winGame loseGame loseAnyLife manifestDread completeDungeon"
instance Word_ Handling where names _ = "tap untap tapOrUntap regenerate transform goad removeFromCombat"
instance Word_ Dealing where names _ = "newTargets castFree castAsFlash castOrCopy cycleOrDiscard cycle tapForMana changeTarget attackWith exchangeControl reveal lookAt"
instance Word_ Doing where names _ = "explores connivesE allMustBlock allMustBlockNow entersPrepared assignDamageAsUnblocked"
instance Word_ Standing where names _ = "noMaximumHandSize idiomMayStayTapped idiomAnyPlayerMayActivate idiomLookAtTopAnyTime"
instance Word_ Flag where names _ = "cantBlock cantAttack cantAttackOrBlock cantBeBlocked cantBeCountered attacksIfAble staysTapped staysTappedNext doesntUntap losesAll mustBeBlocked cantBeRegenerated attacksDespiteDefender notLegendary damageByToughness blocksAdditional blocksAnyNumber noCombatDamage activatedAbilitiesCantBeActivated doesntUntapNext"

-- Objects ----------------------------------------------------------------------------------------------------

placeAt :: At p -> Place
placeAt a = case a of { AtPermanent -> Permanent; AtCard -> Card; AtSpell -> Spell; AtAnywhere -> Anywhere }

-- | An object where the verb needs one: its place is checked.
object :: At p -> Args (Object p)
object a = objects a `checked` \t s -> case s of
  APlayer -> wrong "a player where an object belongs"
  AnObject (Just p) | p /= placeAt a -> wrong ("a " ++ show p ++ " where a " ++ show (placeAt a) ++ " belongs")
  ObjectOrPlayer -> wrong "perhaps a player where an object belongs"
  _ -> count t s

-- | First look at the sort of the term.
checked :: Args a -> (Term -> Sort -> Check ()) -> Args a
checked x f = x { to = \ts -> mapM_ (\t -> sortOf t >>= f t) ts >> to x ts }

permanent :: Args (Object 'Permanent)
permanent = object AtPermanent

-- | An object in a question about its past: what has left is meant as it was. Only for what happens to permanents.
past :: Args (Object 'Permanent)
past = permanent { to = \ts -> do
  ss <- mapM sortOf ts
  case (ts, ss) of
    ([t@(Ref v)], [s@(AnObject (Just Card))]) -> count t s >> return (AsItWas v)
    _ -> to permanent ts }

objects :: At p -> Args (Object p)
objects a = sort_ "object" (Just (Prism GapObject (\o -> case o of { GapObject h -> Just h; _ -> Nothing })))
  ( [ is "this" (\o -> case o of { This -> True; _ -> False }) This
    , plainly ref (Prism The (\o -> case o of { The v -> Just v; _ -> Nothing }))
    , plainly (someOf kind) (Prism (\(v, (r, k)) -> Some v r k) (\o -> case o of { Some v r k -> Just (v, (r, k)); _ -> Nothing }))
    , plainly everyOf (Prism (uncurry Every) (\o -> case o of { Every v k -> Just (v, k); _ -> Nothing }))
    , plainly (named (objects a)) (Prism (uncurry Called) (\o -> case o of { Called v x -> Just (v, x); _ -> Nothing }))
    , word "both" (object a & object a) (Prism (uncurry Both) (\o -> case o of { Both x y -> Just (x, y); _ -> Nothing })) ]
  ++ case a of
       AtPermanent ->
         [ word "host" kind (Prism Host (\o -> case o of { Host k -> Just k; _ -> Nothing }))
         , (plainly ref (Prism AsItWas (\o -> case o of { AsItWas v -> Just v; _ -> Nothing }))) {try = \_ _ -> Nothing} ]
       AtCard ->
         [ word "theRest" ref (Prism Rest (\o -> case o of { Rest v -> Just v; _ -> Nothing }))
         , plainly one (Prism (\(d, (v, k)) -> TheOne d v k) (\o -> case o of { TheOne d v k -> Just (d, (v, k)); _ -> Nothing })) ]
       AtSpell ->
         [ word "theCopy" ref (Prism CopyOf (\o -> case o of { CopyOf v -> Just v; _ -> Nothing }))
         , word "nthOf" (ordinal & player & kind) (Prism (\(n, (p, k)) -> NthOf n p k) (\o -> case o of { NthOf n p k -> Just (n, (p, k)); _ -> Nothing })) ]
       AtAnywhere -> [] )
  where
    one :: Args (Done, (Name, Kind))
    one = Args 1 (\_ ts -> case ts of { [t] | Just (w, _, _) <- theOne t -> not (isNothing (done w)); _ -> False })
      (\ts -> case ts of { [t] | Just (w, v, ks) <- theOne t, Just d <- done w -> (\k -> (d, (v, And k))) <$> mapM (to kind . pure) ks; _ -> no "the one" })
      (\(d, (v, k)) -> case k of
          And ks -> (\ts -> let x = App (the d) [Ref v] in [if null ts then x else App "and" (concat ts ++ [x])]) <$> mapM (from kind) ks
          _ -> Nothing)
    done :: String -> Maybe Done
    done w = called (map toLower (take 1 w) ++ drop 1 w ++ "P")
    the d = "the" ++ (\w -> map toUpper (take 1 w) ++ drop 1 w) (init (wordOf d))

-- | There is something like this; each thing like this; something with a name.
someOf :: Args a -> Args (Name, (Range, a))
someOf x = Args 1 (\e ts -> case ts of { [C.Some _ _ k] -> fits x e [k]; _ -> False })
  (\ts -> case ts of { [C.Some v r k] -> do { r' <- range r; k' <- to x [k]; bind v (kindSort k); return (v, (r', k')) }; _ -> no "some" })
  (\(v, (r, k)) -> do { r' <- rangeBack r; k' <- from x k; case k' of { [t] -> Just [C.Some v r' t]; _ -> Nothing } })

everyOf :: Args (Name, Kind)
everyOf = Args 1 (\_ ts -> case ts of { [C.Every _ _] -> True; _ -> False })
  (\ts -> case ts of { [C.Every v k] -> do { k' <- to kind [k]; bind v (kindSort k); return (v, k') }; _ -> no "every" })
  (\(v, k) -> fmap (C.Every v) <$> from kind k)

named :: Args a -> Args (Name, a)
named x = Args 1 (\e ts -> case ts of { [C.As _ t] -> fits x e [t]; _ -> False })
  (\ts -> case ts of { [C.As v t] -> do { a <- to x [t]; s <- sortOf t; bind v s; return (v, a) }; _ -> no "as" })
  (\(v, a) -> fmap (C.As v) <$> from x a)

thing :: Args Thing
thing = term1 there back
  where
    there t = do
      s <- sortOf t
      count t s
      case s of
        APlayer -> wrong "a player where an object belongs"
        ObjectOrPlayer -> wrong "perhaps a player where an object belongs"
        AnObject (Just Permanent) -> OnBattlefield <$> to (objects AtPermanent) [t]
        AnObject (Just Card) -> ACard <$> to (objects AtCard) [t]
        AnObject (Just Spell) -> OnStack <$> to (objects AtSpell) [t]
        _ -> Somewhere <$> to (objects AtAnywhere) [t]
    back x = case (case x of { OnBattlefield o -> from (objects AtPermanent) o; ACard o -> from (objects AtCard) o; OnStack o -> from (objects AtSpell) o; Somewhere o -> from (objects AtAnywhere) o }) of { Just [t] -> Just t; _ -> Nothing }

-- Players ----------------------------------------------------------------------------------------------------

player :: Args Player
player = players `checked` \_ s -> case s of
  AnObject _ -> wrong "an object where a player belongs"
  ObjectOrPlayer -> wrong "perhaps an object where a player belongs"
  _ -> return ()

players :: Args Player
players = sort_ "player" (Just _GapPlayer)
  [ word "you" nil _You, word "chance" nil _Chance, word "defendingPlayer" nil _DefendingPlayer, word "enchantedPlayer" nil _EnchantedPlayer, word "anyPlayer" nil _AnyPlayer
  , word "controllerOf" thing _ControllerOf, word "ownerOf" thing _OwnerOf
  , plainly ref _ThePlayer
  , plainly (single kind) _SomePlayer
  , plainly everyOf _EveryPlayer
  , plainly (named player) _CalledP ]

-- | There is one like this.
single :: Args a -> Args (Name, a)
single x = (someOf x `as` Prism (\(v, (_, k)) -> (v, k)) (\(v, k) -> Just (v, (Range (Lit 1) (Just (Lit 1)), k))))
  { fits = \e ts -> case ts of { [C.Some _ (C.Range (Num 1) (Just (Num 1))) _] -> fits (someOf x) e ts; _ -> False } }

recipient :: Args Recipient
recipient = sort_ "recipient" Nothing
  [ word "both" (recipient & recipient) _ToBoth
  , word "or" (list recipient) _ToOneOf
  , plainly (only (== APlayer) player) _ToPlayer
  , plainly (only (== ObjectOrPlayer) ref) _ToAny
  , plainly (only (== ObjectOrPlayer) (single kind)) _ToEither
  , plainly permanent _ToObject ]

-- Numbers ----------------------------------------------------------------------------------------------------

range :: C.Range -> Check Range
range (C.Range a b) = Range <$> to number [a] <*> traverse (to number . pure) b

rangeBack :: Range -> Maybe C.Range
rangeBack (Range a b) = C.Range <$> num a <*> maybe (Just Nothing) (fmap Just . num) b
  where num n = from number n >>= \ts -> case ts of { [t] -> Just t; _ -> Nothing }

number :: Args Number
number = sort_ "number" (Just _GapNumber)
  [ plainly (shape (\t -> case t of { Num n -> Just n; _ -> Nothing }) Num) _Lit
  , word "x" nil _X, word "minus" number _Negative, word "times" (number & number) _Times, word "plusQ" (number & number) _Plus, word "manyOrMore" number _OrMore
  , word "numberOf" (inside "and" (counter & inside "onObject" thing)) _CountersOn
  , word "numberOf" (inside "and" (counter & inside "heldBy" player)) _CountersOf
  , word "numberOf" kind _Count
  , word "statOf" (enum & thing) _StatOf, word "greatest" (enum & kind) _Greatest, word "total" (enum & kind) _TotalOf
  , word "lifeTotalOf" player _LifeOf, word "lifeGained" (player & window) _LifeGained, word "level" nil _Level, word "devotion" enum _Devotion, word "manaSpent" thing _ManaSpentOn
  , word "amount" ref _AmountOf, word "lifeLostThisWay" ref _LifeLostIn, word "damagePrevented" ref _DamagePreventedIn ]

counter :: Args CounterKind
counter = (sort_ "counter" Nothing
  [ word "counters" (inside "pTCounter" (inside "change" (number & number))) _PTCounter
  , word "counters" (lexical Names.counters) _NamedCounter
  , word "anyCounters" nil _AnyCounter ])
  { fits = \_ ts -> case ts of { [App f _] -> f `elem` ["counters", "anyCounters"]; _ -> False } }

-- | So many counters, with a name; and where the name is of no use.
counted :: Args (Name, (Range, CounterKind))
counted = someOf counter

counted_ :: Args (Range, CounterKind)
counted_ = counted `as` Prism snd (\x -> Just ([], x))

countedOn :: Args a -> Args (Name, (Range, (CounterKind, a)))
countedOn x = (counted & x) `as` Prism (\((v, (r, k)), a) -> (v, (r, (k, a)))) (\(v, (r, (k, a))) -> Just ((v, (r, k)), a))

-- | "For each": the number of these.
perEach :: Args Number
perEach = term1 (\k -> to number [App "numberOf" [k]]) (\n -> case from number n of { Just [App "numberOf" [k]] -> Just k; _ -> Nothing })

size_ :: Args (Number, Number)
size_ = inside "size" (number & number)

-- Descriptions -----------------------------------------------------------------------------------------------

cardTypes, supertypes :: [String]
cardTypes = words "Artifact Battle Creature Enchantment Instant Kindred Land Planeswalker Sorcery Dungeon Plane Phenomenon Conspiracy Scheme Vanguard"
supertypes = words "Basic Legendary Snow World Ongoing Host Elite"

kind :: Args Kind
kind = sort_ "kind" (Just _GapKind) (
  [ word "and" (list kind) _And, word "or" (list kind) _Or
  , plainly (textIf (`elem` cardTypes)) _CardType, plainly (textIf (`elem` supertypes)) _Supertype
  , plainly (lexical Names.subtypes) _Subtype
  , each _Is
  , non "nonType" (\k -> case k of { CardType _ -> True; _ -> False }), non "nonSuper" (\k -> case k of { Supertype _ -> True; _ -> False })
  , non "nonSubtype" (\k -> case k of { Subtype _ -> True; _ -> False }), non "nonColor" (const True)
  , word "otherThan" (only (== APlayer) player) _OtherThanPlayer, word "otherThan" (only (== ObjectOrPlayer) ref) _OtherThanThat, word "otherThan" thing _OtherThan
  , word "controlledBy" player _ControlledBy, word "notControlledBy" player _NotControlledBy, word "ownedBy" player _OwnedBy, word "castBy" player _CastBy
  , is "inPlay" (\k -> case k of { In (Battlefield []) -> True; _ -> False }) (In (Battlefield [])), word "inZone" zone _In
  , stat "statAtMost" AtMost, stat "statAtLeast" AtLeast, stat "statIs" Equal, word "compared" (enum & enum & number) _StatIs
  , word "totalAtMost" (enum & number) (Prism (\(s, n) -> TotalIs s AtMost n) (\k -> case k of { TotalIs s AtMost n -> Just (s, n); _ -> Nothing }))
  , word "withGreatest" (enum & kind) _HasGreatest
  , word "sharing" (enum & thing) _Shares, word "ofChosenType" ref _OfChosenType, word "ofChosenColor" ref _OfChosenColor, word "ofTraitChoice" enum _OfYourChoice, word "differing" enum _Differing
  , word "with" (conj keyword) _WithKeywords, word "without" keyword _WithoutKeyword, word "withOn" counted_ _WithCounters
  , word "named" text _Named, word "attachedTo" thing _AttachedTo, word "blockingThat" past _BlockingThat, word "targeting" thing _Targeting
  , word "thisWay" doneThen _DoneThisWay, word "doneBy" (player & enum & window) _DoneBy, word "thatDid" (enum & window) _HasDone, word "damagedBy" (thing & window) _DamagedBy
  , word "revealedBy" ref _RevealedBy, word "among" ref _OneOfThose
  , plainly counter _Counters
  , word "colorsSpent" thing _ColorsSpentOn, word "timesKicked" thing _TimesKicked
  , plainly (only (== APlayer) player) _IsPlayer_
  , plainly (aName thing) _IsObject ]
  ++ [word w kind (Prism (DistinctAmong t) (\k -> case k of { DistinctAmong t' x | wordOf t == wordOf t' -> Just x; _ -> Nothing })) | (w, t) <- [("cardTypesAmong", CardType_), ("basicTypesAmong", BasicLandType), ("colorsAmong", Color)]] )
  where
    textIf f = shape (\t -> case t of { App w@(_ : _) [] | f w -> Just w; _ -> Nothing }) (`App` [])
    non w f = word w kind (Prism Non (\k -> case k of { Non x | f x -> Just x; _ -> Nothing }))
    stat w o = word w (enum & number) (Prism (\(s, n) -> StatIs s o n) (\k -> case k of { StatIs s o' n | wordOf o == wordOf o' -> Just (s, n); _ -> Nothing }))
    aName x = x { fits = \_ ts -> case ts of { [Ref _] -> True; [App f []] -> f == "this"; [App "host" [_]] -> True; _ -> False } }

-- | Done in that way: "destroyed this way".
doneThen :: Args (Done, Name)
doneThen = shape (\t -> case t of { App d [Ref v] -> (\x -> (x, v)) <$> called d; _ -> Nothing }) (\(d, v) -> App (wordOf d) [Ref v])

-- Places and times -------------------------------------------------------------------------------------------

zone :: Args Zone
zone = sort_ "zone" (Just _GapZone)
  [ word "handOf" player _Hand, word "libraryOf" player _Library, word "graveyardOf" player _Graveyard, word "aGraveyard" nil _AGraveyard, word "allGraveyards" nil _AllGraveyards, word "singleGraveyard" nil _SingleGraveyard
  , word "exile" nil _Exile, word "openingHand" nil _OpeningHand, word "partyOf" player _PartyOf
  , word "battlefield" nil (Prism (const (Battlefield [])) (\z -> case z of { Battlefield [] -> Just (); _ -> Nothing }))
  , word "under" player (Prism (\p -> Battlefield [Under p]) (\z -> case z of { Battlefield [Under p] -> Just p; _ -> Nothing }))
  , word "entering" entering (Prism (\e -> Battlefield [e]) (\z -> case z of { Battlefield [e] -> Just e; _ -> Nothing }))
  , word "enteringUnder" (entering & player) (Prism (\(e, p) -> Battlefield [e, Under p]) (\z -> case z of { Battlefield [e, Under p] -> Just (e, p); _ -> Nothing }))
  , word "topOf" player _Top, word "topAnyOrder" player _TopAnyOrder, word "fromTheTop" (player & ordinal) _FromTop, word "bottomOf" player _Bottom, word "bottomRandom" player _BottomRandom, word "bottomAnyOrder" player _BottomAnyOrder, word "topOrBottom" player _TopOrBottom
  , word "onTop" nil _BackOnTop, word "backInAnyOrder" nil _BackInAnyOrder
  , word "among" ref _Among, word "or" (list zone) _EitherZone, word "anywhereBut" zone _AnywhereBut ]

entering :: Args Entering
entering = sort_ "entering" Nothing
  [ word "tappedIn" nil _EnterTapped, word "tappedAttackingIn" nil _EnterTappedAttacking, word "transformedIn" nil _EnterTransformed
  , word "countersIn" counted_ _EnterWithCounters, word "attachedIn" thing _EnterAttachedTo ]

window :: Args Window
window = sort_ "window" Nothing
  [ word "thisTurnW" nil _ThisTurnW, word "lastTurnW" nil _LastTurnW, word "ever" nil _Ever, word "thisWayW" ref _ThisWay, word "duringW" (inside "stepOf" (enum & enum)) _During ]

duration :: Args Duration
duration = sort_ "duration" (Just _GapDuration)
  [ word "always" nil _Always, word "noEnd" nil _NoEnd, word "thisTurn" nil _ThisTurn, word "untilYourNextTurn" nil _UntilYourNextTurn, word "nextTurnSpan" nil _UntilEndOfYourNextTurn
  , word "onEachYourTurn" nil _OnYourTurns, word "onceInYourTurns" nil _OnceEachYourTurn, word "while" condition _While, word "forAsLongAs" condition _ForAsLongAs ]

-- Events and conditions --------------------------------------------------------------------------------------

event :: Args Event
event = sort_ "event" (Just _GapEvent)
  [ plainly (named event) _CalledE, word "or" (list event) _Either_
  , word "everyTurn" event _EachTurn, word "eachTimeThisTurn" event _EachTimeThisTurn, word "thisTurn" event _InThisTurn, word "nextTime" event _NextTime, word "firstTime" event _FirstTime
  , word "drawNth" (player & ordinal) _DrawsNth, word "inTurnOf" (event & player) _DuringTurnOf, word "while" (event & condition) _OnlyWhile
  , word "done" ref _WhenDone, word "endOfCombat" nil _EndOfCombat
  , word "atBeginning" (inside "stepOf" (enum & enum)) _Begins, word "atBeginning" (inside "stepOfPlayer" (enum & player)) _BeginsFor
  , word "dealsCombatDamage" (thing & recipient) (dealt CombatDamage), word "dealsDamage" (thing & recipient) (dealt AnyDamage)
  , word "dealsAny" (thing & enum) (Prism (\(o, d) -> DealsDamage d (Just o) Nothing) (\e -> case e of { DealsDamage d (Just o) Nothing -> Just (o, d); _ -> Nothing }))
  , word "damageDealt" (enum & recipient) (Prism (\(d, r) -> DealsDamage d Nothing (Just r)) (\e -> case e of { DealsDamage d Nothing (Just r) -> Just (d, r); _ -> Nothing }))
  , verbs permanent _Happens, verbs (permanent & permanent) _Meets
  , word "attacksThat" (permanent & recipient) _AttacksThat, word "becomesTargetOf" (thing & player) _BecomesTargetOf, word "arePutOn" (countedOn thing) _CountersPut
  , word "toAGraveyard" thing (Prism (\o -> PutInGraveyard o Nothing Nothing) (\e -> case e of { PutInGraveyard o Nothing Nothing -> Just o; _ -> Nothing }))
  , word "toGraveyardFromAnywhere" thing (Prism (\o -> PutInGraveyard o Nothing (Just AnyZone)) (\e -> case e of { PutInGraveyard o Nothing (Just AnyZone) -> Just o; _ -> Nothing }))
  , word "toGraveyardOfAnywhere" (thing & player) (Prism (\(o, p) -> PutInGraveyard o (Just p) (Just AnyZone)) (\e -> case e of { PutInGraveyard o (Just p) (Just AnyZone) -> Just (o, p); _ -> Nothing }))
  , word "toGraveyardOfFrom" (thing & player & zone) (Prism (\(o, (p, z)) -> PutInGraveyard o (Just p) (Just z)) (\e -> case e of { PutInGraveyard o (Just p) (Just z) -> Just (o, (p, z)); _ -> Nothing }))
  , word "leavesGraveyardOf" (thing & player) _LeavesGraveyard
  , word "controlsNone" (player & kind) _ControlsNone
  , plainly playerActs _Does ]
  where
    dealt d = Prism (\(o, r) -> DealsDamage d (Just o) (Just r)) (\e -> case e of { DealsDamage d' (Just o) (Just r) | wordOf d == wordOf d' -> Just (o, r); _ -> Nothing })
    -- "draw(you, 1)": the player stands first in the act.
    playerActs = Args 1 (\e ts -> case ts of { [App _ (p : _)] -> sortIn e p == APlayer; _ -> False })
      (\ts -> case ts of { [App f (p : xs)] -> (,) <$> to player [p] <*> to act [App f xs]; _ -> no "act" })
      (\(p, a) -> do { ps <- from player p; as_ <- from act a; case as_ of { [App f xs] -> Just [App f (ps ++ xs)]; _ -> Nothing } })

-- | What has died is a card from then on. Only once it has happened, not where it is replaced.
departed :: Term -> Check ()
departed e = case e of
  C.As _ x -> departed x
  App "dies" [o] -> goes (Just Card) o
  App f [x] | f `elem` words "thisTurn nextTime firstTime eachTimeThisTurn everyTurn" -> departed x
  _ -> return ()

condition :: Args Condition
condition = sort_ "condition" (Just _GapCondition)
  [ word "not" condition _Not, word "andCond" (condition & condition) _AllOf, word "orCond" (condition & condition) _AnyOf, each _It's, word "qCompared" (number & enum & number) _Compare
  , word "done" ref _Done, word "doneNow" (thing & doneThen) _WasDone, word "did" (player & still act & window) _Did, word "doesNot" (player & still act) _DoesNot, word "cantDo" player _CantDo
  , word "searched" (zone & ref) _SearchedIt, word "resolvedNth" ordinal _NthTimeThisTurn
  , word "happened" (past & enum & window) (Prism (\(o, (h, w)) -> Happened o h Nothing w) (\c -> case c of { Happened o h Nothing w -> Just (o, (h, w)); _ -> Nothing }))
  , word "happened" (past & inside "underControl" (enum & player) & window) (Prism (\(o, ((h, p), w)) -> Happened o h (Just p) w) (\c -> case c of { Happened o h (Just p) w -> Just (o, ((h, p), w)); _ -> Nothing }))
  , word "happened" (object AtSpell & (exactly "isCast" .& window)) _SpellWasCast
  , word "controls" (player & inside "moreThan" (kind & player)) _ControlsMore, word "controls" (player & thing) _Controls, word "hadControl" (player & thing) _HadControl
  , word "hasThings" (player & inside "moreThan" (kind & player)) _HasMoreCards, word "hasThings" (player & thing) _HasCards
  , word "thereAre" thing _ThereAre, word "isA" (thing & kind) _IsA, word "wasA" (thing & kind) _WasA, word "isIn" (thing & zone) _IsIn
  , word "hasOn" (thing & counted_) _Has_, word "hadOn" (thing & counted_) _Had_, word "targetsThat" (thing & only (`notElem` [APlayer, ObjectOrPlayer, AnObject (Just Permanent)]) thing) _TargetsObject, word "targetsThat" (thing & recipient) _Targets
  , word "kicked" thing _WasKicked, word "bargained" thing _WasBargained, word "wasSpentOn" (mana & thing) _WasSpentOn, word "wasCastFrom" (thing & zone) _WasCastFrom ]

-- Keywords, mana, tokens -------------------------------------------------------------------------------------

keyword :: Args Keyword
keyword = sort_ "keyword" (Just _GapKeyword) (
  [ word "kwCost" (lexical Names.keywordsCost & mana) (Prism (\(k, m) -> Keyword k [ForMana m]) (\x -> case x of { Keyword k [ForMana m] -> Just (k, m); _ -> Nothing }))
  , word "kwNum" (lexical Names.keywordsNum & number) (Prism (\(k, n) -> Keyword k [ByNumber n]) (\x -> case x of { Keyword k [ByNumber n] -> Just (k, n); _ -> Nothing }))
  , word "kwNumCost" (lexical Names.keywordsNumCost & number & mana) (Prism (\(k, (n, m)) -> Keyword k [ByNumber n, ForMana m]) (\x -> case x of { Keyword k [ByNumber n, ForMana m] -> Just (k, (n, m)); _ -> Nothing }))
  , word "kwDash" (lexical Names.keywordsCost & conj cost) (Prism (\(k, as_) -> Keyword k [ByActs as_]) (\x -> case x of { Keyword k [ByActs as_] -> Just (k, as_); _ -> Nothing }))
  , word "protectionFrom" enum (Prism (\c -> Keyword "protection" [FromColor c]) (\x -> case x of { Keyword "protection" [FromColor c] -> Just c; _ -> Nothing }))
  , word "protectionFromBoth" (enum & enum) (Prism (\(c, d) -> Keyword "protection" [FromColor c, FromColor d]) (\x -> case x of { Keyword "protection" [FromColor c, FromColor d] -> Just (c, d); _ -> Nothing }))
  , word "prototype" (mana & size_) (Prism (\(m, (a, b)) -> Keyword "prototype" [ForMana m, ByNumber a, ByNumber b]) (\x -> case x of { Keyword "prototype" [ForMana m, ByNumber a, ByNumber b] -> Just (m, (a, b)); _ -> Nothing })) ]
  ++ [word w (kind & mana) (Prism (\(k, m) -> Keyword n [For k, ForMana m]) (\x -> case x of { Keyword n' [For k, ForMana m] | n == n' -> Just (k, m); _ -> Nothing })) | (w, n) <- [("craftWith", "craft"), ("spliceOnto", "splice")]]
  ++ [word w kind (Prism (\k -> Keyword n [For k]) (\x -> case x of { Keyword n' [For k] | n == n' -> Just k; _ -> Nothing })) | (w, n) <- [("enchant", "enchant"), ("affinityFor", "affinity"), ("champion", "champion"), ("protectionFromKind", "protection")]]
  ++ [ plainly (shape (\t -> case t of { App k [] | S.member k (Names.keywords0 <> grammarKeywords) -> Just k; _ -> Nothing }) (`App` [])) (Prism (`Keyword` []) (\x -> case x of { Keyword k [] -> Just k; _ -> Nothing })) ] )
  where
    cost = sort_ "cost" Nothing [plainly mana _PayMana, plainly act (Prism id Just)]

-- | A name of a lexical class (`generated/Names.hs`): any other word has no form here, so a misspelt name is refused.
-- | Keywords that the grammar writes as functions of its own (`Oracle.gf`, nullary functions of category `Keyword`), not from the lexicon.
grammarKeywords :: S.Set String
grammarKeywords = S.fromList (words "enchantPlayer protectionOfChoice chooseBackground protectionChosenColor protectionChosenPlayer protectionEverything")

lexical :: S.Set String -> Args String
lexical ns = shape (\t -> case t of { App w [] | S.member w ns -> Just w; _ -> Nothing }) (`App` [])

mana :: Args Mana
mana = shape (\t -> case t of { App s@('{' : _) [] | all symbol (symbols s) -> Just (Mana (symbols s)); _ -> Nothing }) (\(Mana ss) -> App (concat ["{" ++ s ++ "}" | s <- ss]) [])
  where symbol y = not (null y) && all isDigit y || S.member y Names.manaSymbols   -- a generic amount, or a symbol of the lexicon
        symbols s = case s of { '{' : r -> let (a, b) = break (== '}') r in a : symbols (drop 1 b); _ -> [] }

made :: Args ManaMade
made = sort_ "mana" Nothing
  [ word "eitherMana" (mana & mana) (Prism (\(x, y) -> OneOf [x, y]) (\m -> case m of { OneOf [x, y] -> Just (x, y); _ -> Nothing }))
  , word "threeMana" (mana & mana & mana) (Prism (\(x, (y, z)) -> OneOf [x, y, z]) (\m -> case m of { OneOf [x, y, z] -> Just (x, (y, z)); _ -> Nothing }))
  , word "anyColor" number _AnyColor, word "anyOneColor" number _OneColor, word "anyCombination" number _Combination, word "times" (made & number) _Multiplied, word "extraManaOf" made _Additional
  , plainly mana _Fixed ]

token :: Args Token
token = sort_ "token" Nothing
  [ word "tokenWith" (token & conj keyword) (Prism (\(t, ks) -> t {keywords = ks}) (\t -> if null (keywords t) then Nothing else Just (t {keywords = []}, keywords t)))
  , word "tokenNamed" (token & text) (Prism (\(t, n) -> t {title_ = Just n}) (\t -> (\n -> (t {title_ = Nothing}, n)) <$> title_ t))
  , word "tokenSizedTapped" (size_ & kind) (sized [EnterTapped]), word "tokenSized" (size_ & kind) (sized [])
  , plainly kind (Prism (\k -> Token Nothing k Nothing [] [] []) (\t -> case (size t, enters t) of { (Nothing, []) -> Just (looks t); _ -> Nothing })) ]
  where sized es = Prism (\(s, k) -> Token (Just s) k Nothing [] es []) (\t -> case (size t, enters t, es) of { (Just s, [], []) -> Just (s, looks t); (Just s, [EnterTapped], [_]) -> Just (s, looks t); _ -> Nothing })

-- What is done -----------------------------------------------------------------------------------------------

act :: Args Act
act = sort_ "act" (Just _GapAct)
  [ word "payMana" mana _PayMana, word "tapSelf" nil _TapThis, word "untapSelf" nil _UntapThis, word "payLife" number _PayLife
  , is "loyaltyZero" (\a -> case a of { Loyalty (Lit 0) -> True; _ -> False }) (Loyalty (Lit 0))
  , word "loyaltyDown" number (Prism (Loyalty . Negative) (\a -> case a of { Loyalty (Negative n) -> Just n; _ -> Nothing })), word "loyaltyUp" number _Loyalty
  , word "payEnergyN" number _PayEnergy, word "getEnergy" energy _GetEnergy
  , word "draw" number _Draw, word "mill" number _Mill, word "gainLife" number _GainLife, word "loseLife" number _LoseLife, word "loseHalf" (exactly "roundedUp") _LoseHalfLife, word "gainAnyLife" nil _GainAnyLife
  , word "act0" (lexical (Names.actions0 <> Names.actionsNum)) (Prism (`KeywordAction` Nothing) (\a -> case a of { KeywordAction w Nothing -> Just w; _ -> Nothing }))
  , word "actN" (lexical Names.actionsNum & number) (Prism (\(w, n) -> KeywordAction w (Just n)) (\a -> case a of { KeywordAction w (Just n) -> Just (w, n); _ -> Nothing }))
  , word "amass" (lexical Names.subtypes & number) _Amass, word "expend" number _Expend, each _Deed
  , after moved (word "move" (thing & zone & opt (inside "from" zone)) _Move)
  , word "exileZone" zone _ExileZone, word "shuffleZone" (zone & zone) _ShuffleInto
  , after (first (Just Card)) (word "destroy" permanent (Prism (`Destroy` True) (\a -> case a of { Destroy o True -> Just o; _ -> Nothing })))
  , after (first (Just Card)) (word "destroy" (permanent &. exactly "cantBeRegenerated") (Prism (`Destroy` False) (\a -> case a of { Destroy o False -> Just o; _ -> Nothing })))
  , after (first (Just Card)) (word "sacrifice" permanent _Sacrifice), word "discard" (object AtCard) _Discard, word "discardHand" nil _DiscardHand
  , after (first (Just Card)) (word "counterSpell" (object AtSpell) _Counter), after (first (Just Card)) (word "exileUntilLeaves" thing _ExileUntilLeaves)
  , verbs permanent _Handle, verbs thing _With, word "attach" (thing & permanent) _Attach
  , word "putOn" (inside "countersOf" thing & thing) _PutCountersOf, word "putOn" (countedOn thing) _PutCounters, word "remove" (countedOn thing) _RemoveCounters
  , word "doubleNumber" (inside "and" (counter & inside "onObject" thing)) _DoubleCounters, word "getCounters" counted _GetCounters, word "distribute" (countedOn (inside "amongObjects" ref)) _Distribute
  , word "createAttacking" (number & token) (Prism (\(n, t) -> Create n t {enters = [EnterTappedAttacking]}) (\a -> case a of { Create n t | [EnterTappedAttacking] <- enters t -> Just (n, t {enters = []}); _ -> Nothing }))
  , word "create" (number & token & list given) (Prism (\(n, (t, gs)) -> Create n t {grants = gs}) (\a -> case a of { Create n t -> Just (n, (t {grants = []}, grants t)); _ -> Nothing }))
  , word "createCopy" (number & thing & exceptions) _CreateCopy, word "copy" (thing & exceptions) _Copy, word "getEmblem" (list given) _GetEmblem
  , word "cast" (thing & opt (inside "from" zone)) _Cast, word "play" (thing & opt (inside "from" zone)) _Play
  , word "addMana" made _AddMana, word "shuffle" nil _Shuffle, word "searchLibrary" nil _SearchLibrary, word "search" (list zone) _SearchZones, word "revealHand" nil _RevealHand, word "lookAtHand" player _LookAtHand
  , word "lookAtTop" (number & player) _LookAtTop, word "revealTop" (number & player) _RevealTop, word "exileTop" (number & player) _ExileTop, word "manifestTop" (number & player) _ManifestTop
  , word "revealUntil" kind _RevealUntil, word "exileUntil" kind _ExileUntil
  , word "attack" nil _Attack, word "skipNext" enum _SkipNext, word "choose" choosable _Choose_, word "eitherOf" (act & act) _EitherOf ]
  where
    first p ts = mapM_ (goes p) (take 1 ts)
    moved ts = case ts of
      o : App z _ : _ -> goes (Just (if z `elem` words "battlefield entering under enteringUnder" then Permanent else Card)) o
      _ -> return ()
    energy = term1 (maybe (no "energy") (return . Lit) . up) (\n -> case n of { Lit k | k > 0 -> Just (iterate (\e -> App "moreEnergy" [e]) (App "oneEnergy" []) !! (k - 1)); _ -> Nothing })
    up e = case e of { App "oneEnergy" [] -> Just 1; App "moreEnergy" [x] -> (+ 1) <$> up x; _ -> Nothing }

-- | "Except it has flying": changes to a copy.
exceptions :: Args [Change]
exceptions = optList (inside "except" (list change))

-- | What is chosen when it is not an object. A chosen player is a player.
choosable :: Args (Name, Choosable)
choosable = Args 1 (\e ts -> case ts of { [C.As _ t] -> fits choice e [t]; _ -> fits choice e ts })
  (\ts -> case ts of { [C.As v t] -> do { c <- to choice [t]; bind v (case c of { APlayer_ -> APlayer; AnOpponent -> APlayer; _ -> Other }); return (v, c) }; _ -> (,) [] <$> to choice ts })
  (\(v, c) -> (if null v then id else fmap (C.As v)) <$> from choice c)
  where choice = enum :: Args Choosable

-- | An ability given to something: "this" is another object there, the names around it are still known.
given :: Args Ability
given = Args 1 (\_ ts -> case ts of { [C.Ability _] -> True; _ -> False })
  (\ts -> case ts of { [C.Ability a] -> do { s <- gets sorts; x <- ability a; modify (\e -> e {sorts = s}); return x }; _ -> no "an ability" })
  (\a -> Just [C.Ability (plain a)])

change :: Args Change
change = sort_ "change" (Just _GapChange)
  [ plainly given _Grants, word "gets" (inside "change" (number & number)) _Gets, word "basePT" size_ _BaseSize, word "has" (conj keyword) _HasKeywords, word "loses" (conj keyword) _Loses, word "hasAbilitiesOf" thing _HasAbilitiesOf, each _Flag
  , word "cantBeBlockedBy" kind _CantBeBlockedBy, word "blockedOnlyBy" kind _BlockedOnlyBy, word "cantBeBlockedByMoreThan" number _BlockedByAtMost, word "blocksOnly" kind _BlocksOnly, word "cantBlockIt" permanent _CantBlockThat, word "blocksIfAble" permanent _MustBlock
  , word "costsLess" mana (Prism (`CostsLess` Nothing) (\c -> case c of { CostsLess m Nothing -> Just m; _ -> Nothing }))
  , word "costsLessForEach" (mana & perEach) (Prism (\(m, n) -> CostsLess m (Just n)) (\c -> case c of { CostsLess m (Just n) -> Just (m, n); _ -> Nothing }))
  , word "costsMore" mana _CostsMore, word "costsMoreEachTarget" mana _CostsMorePerTarget, word "lessToActivate" mana _LessToActivate
  , word "isAlso" kind (Prism (`AlsoIs` Nothing) (\c -> case c of { AlsoIs k Nothing -> Just k; _ -> Nothing }))
  , word "isSizedAlso" (size_ & kind) (Prism (\(s, k) -> AlsoIs k (Just s)) (\c -> case c of { AlsoIs k (Just s) -> Just (s, k); _ -> Nothing }))
  , word "becomesAttr" kind (Prism (\k -> Becomes k Nothing []) (\c -> case c of { Becomes k Nothing [] -> Just k; _ -> Nothing }))
  , word "becomes" (size_ & kind) (Prism (\(s, k) -> Becomes k (Just s) []) (\c -> case c of { Becomes k (Just s) [] -> Just (s, k); _ -> Nothing }))
  , word "becomesWith" (size_ & kind & conj keyword) (Prism (\(s, (k, ks)) -> Becomes k (Just s) ks) (\c -> case c of { Becomes k (Just s) ks -> Just (s, (k, ks)); _ -> Nothing }))
  , word "becomesTrait" enum _BecomesChosen, word "becomesCopy" (thing & exceptions) _BecomesCopyOf
  , word "gainControl" thing _Controls_, word "may" act _May_, word "cannot" act _Cannot ]

fact :: Args Fact
fact = sort_ "fact" (Just _GapFact)
  [ word "deal" (thing & number & recipient) _Deal, word "dealDivided" (thing & number & among) _DealDivided, word "fights" (permanent & permanent) _Fights, verbs permanent _ItDoes
  , word "entersTapped" thing _EntersTapped, word "entersWith" (thing & counted) _EntersWith, word "enterAsCopy" (thing & exceptions) _EnterAsCopy, word "arePutOn" (countedOn thing) _CountersArePut
  , word "pTEqual" (permanent & number) _SizeEqual, word "powerEqual" (permanent & number) _PowerEqual, word "toughnessEqual" (permanent & number) _ToughnessEqual
  , word "preventCombatDamage" nil (Prism (const (Prevent CombatDamage Nothing Nothing)) (\f -> case f of { Prevent CombatDamage Nothing Nothing -> Just (); _ -> Nothing }))
  , word "preventBy" (enum & thing) (Prism (\(d, o) -> Prevent d (Just o) Nothing) (\f -> case f of { Prevent d (Just o) Nothing -> Just (d, o); _ -> Nothing }))
  , word "preventTo" (enum & recipient) (Prism (\(d, r) -> Prevent d Nothing (Just r)) (\f -> case f of { Prevent d Nothing (Just r) -> Just (d, r); _ -> Nothing }))
  , word "preventToAndBy" (enum & thing) _PreventToAndBy, word "preventNext" (number & recipient) _PreventNext, word "preventThatDamage" (opt number) _PreventThat, word "redirectNext" (number & recipient & recipient) _RedirectNext
  , word "thisTurn" fact _ForTurn, word "stillIs" (thing & kind) _StillIs, word "becomeLevel" number _BecomeLevel, each _Standing ]

among :: Args Among
among = sort_ "among" Nothing
  ( word "amongObjects" ref _AmongThose
  : [word w nil (Prism (const (AmongAnyTargets (Range (Lit a) (Lit <$> b)))) (\x -> case x of { AmongAnyTargets (Range (Lit a') b') | a' == a, fmap lit b' == fmap Just b -> Just (); _ -> Nothing }))
    | (w, a, b) <- [("anyTargets", 0, Nothing), ("oneOrTwoTargets", 1, Just 2), ("upToThreeTargets", 0, Just 3)]] )
  where lit n = case n of { Lit k -> Just k; _ -> Nothing }

-- Statements -------------------------------------------------------------------------------------------------

target :: C.Target -> Check Target
target (C.Target v r k) = do { r' <- range r; k' <- to kind [k]; bind v (kindSort k); return (Target v r' k') }

block :: [C.Stmt] -> Check [Stmt]
block = mapM stmt

-- | What may or may not happen: afterwards a thing can be in either place.
maybe_ :: Check a -> Check a
maybe_ m = do
  before <- gets sorts
  x <- m
  modify (\e -> e {sorts = M.unionWith (\a b -> if a == b then a else case (a, b) of { (AnObject _, AnObject _) -> AnObject Nothing; _ -> a }) before (sorts e)})
  return x

one_ :: Args a -> Term -> Check a
one_ x t = to x [t]

stmt :: C.Stmt -> Check Stmt
stmt s = case s of
  C.Act v p a -> do { p' <- one_ player p; a' <- one_ act a; bind v (result a); return (Act v p' a') }
  C.Fact v a -> Fact v <$> one_ fact a
  C.Choose v p r k -> do { p' <- one_ player p; r' <- range r; k' <- one_ kind k; bind v (kindSort k); return (Choose v p' r' k') }
  C.May v p b -> May v <$> one_ player p <*> maybe_ (block b)
  C.If v c a b -> do { c' <- one_ condition c; a' <- maybe_ (block a); If v c' a' <$> maybe_ (block b) }
  C.EachPlayer v k b -> do { k' <- one_ kind k; bind v (kindSort k); EachPlayer v k' <$> block b }
  C.Times n b -> Repeat <$> one_ number n <*> block b
  C.Lasting v w o cs -> do { w' <- one_ duration w; o' <- one_ subject o; Lasting v w' o' <$> mapM (one_ change) cs }
  C.Later v e ts b -> do { e' <- one_ event e; maybe_ (do { departed e; ts' <- mapM target ts; Later v e' ts' <$> block b }) }
  C.Let n -> Let <$> one_ number n
  C.Block v b -> Block v <$> block b
  C.Replace v e b -> do { e' <- one_ event e; Replace v e' <$> maybe_ (block b) }
  where
    result a = case a of
      App f _ | f `elem` ["create", "createCopy", "createAttacking"] -> AnObject (Just Permanent)
              | f `elem` words "lookAtTop revealTop exileTop mill revealUntil exileUntil exileZone" -> AnObject (Just Card)
      _ -> Other

subject :: Args Subject
subject = sort_ "subject" Nothing [word "thisAbility" nil _AboutThisAbility, plainly (only (== APlayer) player) _AboutPlayer, plainly thing _About]

limits_ :: Term -> Check [Limit]
limits_ t = case t of { App "activate" [App "and" xs] -> mapM (one_ use) xs; App "activate" [x] -> pure <$> one_ use x; _ -> pure <$> one_ limit t }

-- | When it may be used; other limits.
use, limit :: Args Limit
use = sort_ "use" (Just _GapLimit)
  [ word "asSorcery" nil _AsSorcery, word "onceEachTurn" nil _OncePerTurn, word "inYourTurn" nil _DuringYourTurn, word "inStep" (inside "stepOf" (enum & enum)) _InStep, word "beforeAttackers" nil _BeforeAttackers, word "onceOnly" nil _OnceOnly, word "whenTrue" condition _OnlyIf ]
limit = sort_ "limit" (Just _GapLimit)
  [ word "triggersOnceEachTurn" nil _TriggersOnce, word "doOnceEachTurn" nil _DoOnce, word "spendOnlyOn" thing _SpendOnlyOn, word "lessToActivateForEach" (mana & perEach) _CheaperBy, word "rule" text _Rule ]

ability :: C.Ability -> Check Ability
ability a = do
  early <- case C.form a of
    C.Triggered e -> (Triggered <$> one_ event e) <* departed e
    C.Keyword k -> KeywordF <$> one_ keyword k
    C.Activated c -> Activated <$> block c
    C.Spell -> return SpellF
    C.Static -> return Static
    C.AsEnters -> return AsEnters
    C.AdditionalCost -> return AdditionalCost
    C.AlternativeCost -> return AlternativeCost
    C.Chapter c -> return (Chapter c)
    C.Unread s ws t -> return (Unread s ws t)
  g <-mapM (one_ condition) (C.gate a)
  ls <- concat <$> mapM limits_ (C.limits a)
  ts <- mapM target (C.targets a)
  b <- block (C.body a)
  m <- case C.modes a of { Nothing -> return Nothing; Just (r, ms) -> do { r' <- range r; xs <- mapM (\(t, y) -> (,) <$> mapM target t <*> block y) ms; return (Just (r', xs)) } }
  return (Ability early g ls ts b m)

-- | The ability in the IR, with what was learned on the way; or the type error.
typed :: C.Ability -> Either String (Ability, Env)
typed a = case runStateT (ability (norm a)) (Env M.empty (Places 0 0 0) []) of
  Right x -> Right x
  Left (Wrong w) -> Left ("type: " ++ w)
  Left (NoForm w) -> Left ("no form, and no hole for it: " ++ w)

-- Back to the core language ----------------------------------------------------------------------------------

plain :: Ability -> C.Ability
plain a = C.Ability_ f (map (un condition) (gate a)) (lims (limits a)) (map tgt (targets a)) (map st (body a)) (fmap (\(r, ms) -> (rng r, [(map tgt t, map st b) | (t, b) <- ms])) (modes a))
  where
    f = case form a of
      SpellF -> C.Spell; Static -> C.Static; AsEnters -> C.AsEnters; AdditionalCost -> C.AdditionalCost; AlternativeCost -> C.AlternativeCost; Chapter c -> C.Chapter c; Unread s ws t -> C.Unread s ws t
      Triggered e -> C.Triggered (un event e); Activated c -> C.Activated (map st c); KeywordF k -> C.Keyword (un keyword k)
    un :: Args b -> b -> Term
    un x b = case from x b of { Just [t] -> t; _ -> App "?" [] }
    rng = fromMaybe (C.Range (App "?" []) Nothing) . rangeBack
    lims ls =
      let (used, rest) = partition (\l -> case l of { GapLimit h -> expected h == "use"; _ -> maybe False (const True) (from use l) }) ls
      in [App "activate" [case map (un use) used of { [x] -> x; xs -> App "and" xs }] | not (null used)] ++ map (un limit) rest
    tgt (Target v r k) = C.Target v (rng r) (un kind k)
    st s = case s of
      Act v p x -> C.Act v (un player p) (un act x)
      Fact v x -> C.Fact v (un fact x)
      Choose v p r k -> C.Choose v (un player p) (rng r) (un kind k)
      May v p b -> C.May v (un player p) (map st b)
      If v c x y -> C.If v (un condition c) (map st x) (map st y)
      EachPlayer v k b -> C.EachPlayer v (un kind k) (map st b)
      Repeat n b -> C.Times (un number n) (map st b)
      Lasting v w o cs -> C.Lasting v (un duration w) (un subject o) (map (un change) cs)
      Later v e ts b -> C.Later v (un event e) (map tgt ts) (map st b)
      Let n -> C.Let (un number n)
      Replace v e b -> C.Replace v (un event e) (map st b)
      Block v b -> C.Block v (map st b)
