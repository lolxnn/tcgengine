{-# LANGUAGE DataKinds, GADTs, KindSignatures, StandaloneDeriving #-}
-- | The typed IR. A card's meaning as data: each sort of thing has a type of its own, so a player cannot
-- stand where an object belongs, and an object's type says where it is: a permanent, a card or a spell. "Destroy" takes a
-- permanent, "discard" a card, "counter" a spell.
--
-- It holds meaning, not wording: one constructor for "+1/+1 for each Elf" and "+X/+X where X is ...", one comparison for
-- "10 or less life", "power 4 or greater" and "eight or more cards". `Wording.hs` lists what is merged. Keyword actions
-- stay words (scry, mill); what they do is left to the engine. Names follow the engine's card language where both agree.
module IR where

import Core (Term)
import Tree (Path)

type Name = Path

-- | What has no form yet (docs/theory.md, layer 4): what was expected, what was said, the word that is missing, and the
-- names in scope with their sorts. A program with holes is still a program: the rest of it is checked, and it goes back.
data Hole = Hole { expected :: String, said :: Term, lacking :: String, scope :: [(Name, Sort)] } deriving Show

-- | What is known of a name.
data Sort = AnObject (Maybe Place) | APlayer | ObjectOrPlayer | Other deriving (Eq, Show)

-- Objects and players ----------------------------------------------------------------------------------------

-- | Where an object is. The zone, if it matters, is said by its description.
-- 'Spell' is anything on the stack: abilities can be countered and copied like spells.
-- 'Anywhere' is an object whose place is not known: no verb that needs a place takes it.
data Place = Permanent | Card | Spell | Anywhere deriving (Eq, Show)

data At (p :: Place) where
  AtPermanent :: At 'Permanent
  AtCard :: At 'Card
  AtSpell :: At 'Spell
  AtAnywhere :: At 'Anywhere

-- | One object or several, singled out.
data Object (p :: Place) where
  This :: Object p                              -- what has the ability; it is wherever the ability works
  Host :: Kind -> Object 'Permanent             -- what this is attached to, as the card calls it: "enchanted land"
  The :: Name -> Object p                       -- something named before
  Some :: Name -> Range -> Kind -> Object p     -- there is one, or so many
  Every :: Name -> Kind -> Object p
  Called :: Name -> Object p -> Object p
  AsItWas :: Name -> Object 'Permanent          -- something that has left, as it last was there
  TheOne :: Done -> Name -> Kind -> Object 'Card  -- what was sacrificed (exiled, discarded) then, as it last was
  Rest :: Name -> Object 'Card                  -- the others of those cards
  CopyOf :: Name -> Object 'Spell               -- the copy made then
  NthOf :: Int -> Player -> Kind -> Object 'Spell  -- that player's second spell
  Both :: Object p -> Object p -> Object p
  GapObject :: Hole -> Object p

-- | An object where any place will do, or where its place is not known.
data Thing = OnBattlefield (Object 'Permanent) | ACard (Object 'Card) | OnStack (Object 'Spell) | Somewhere (Object 'Anywhere)

data Player = You | Chance | DefendingPlayer | EnchantedPlayer | AnyPlayer | ControllerOf Thing | OwnerOf Thing | ThePlayer Name
  | SomePlayer Name Kind | EveryPlayer Name Kind | CalledP Name Player | GapPlayer Hole

data Recipient = ToObject (Object 'Permanent) | ToPlayer Player | ToAny Name | ToBoth Recipient Recipient
  | ToEither Name Kind                          -- some object or player like this
  | ToOneOf [Recipient]

-- | A predicate over objects (or players, or counters).
data Kind = And [Kind] | Or [Kind] | Non Kind | Is Status | CardType String | Supertype String | Subtype String | Named String
  | OtherThan Thing | OtherThanPlayer Player | OtherThanThat Name | IsObject Thing | IsPlayer_ Player | OneOfThose Name
  | ControlledBy Player | NotControlledBy Player | OwnedBy Player | CastBy Player | In Zone
  | StatIs Stat Order Number | HasGreatest Stat Kind
  | TotalIs Stat Order Number                   -- of all that are chosen, together
  | Shares Trait Thing | OfChosenType Name | OfChosenColor Name
  | OfYourChoice Trait                          -- chosen now: "of the creature type of your choice"
  | Differing Trait                             -- no two of them alike in this
  | WithKeywords [Keyword] | WithoutKeyword Keyword | WithCounters Range CounterKind
  | AttachedTo Thing | BlockingThat (Object 'Permanent) | Targeting Thing | RevealedBy Name
  | DoneThisWay Done Name | DoneBy Player Done Window | HasDone Happening Window | DamagedBy Thing Window
  | Counters CounterKind                        -- counters, not objects
  | DistinctAmong Trait Kind                    -- the card types (colors, basic land types) there are among these
  | ColorsSpentOn Thing | TimesKicked Thing
  | GapKind Hole

data Status = IsCard | IsSpell | IsPermanent | IsToken | NonToken | IsPlayer | IsOpponent | Tapped | Untapped | Attacking | Blocking | AttackingOrBlocking
  | White | Blue | Black | Red | Green | Colorless | Multicolored | Historic | FaceDown | OfTheirChoice | IsSource | SpellOrAbility | Enchanted | Equipped | Commander
  | CreatureS | PlaneswalkerS | BattleS         -- the three permanents of "any target"
  | InHand | ByYourChoice | Modified | ExiledWithThis | Prepared | Goaded | ACommander | YourCommander | SpellOrPermanent | SingleTarget | DifferentlyNamed | ActivatedAbility | TriggeredAbility | AnyAbility
  deriving (Eq, Enum, Bounded)

data Trait = Name_ | Color | CreatureType | CardType_ | BasicLandType | PowerOf | ToughnessOf | ManaValueOf deriving (Eq, Enum, Bounded)

-- | What is chosen when it is not an object: "as this enters, choose a color".
data Choosable = AColor | ACreatureType | ACardType | APlayer_ | AnOpponent deriving (Eq, Enum, Bounded)

data Done = Destroyed | Exiled | Sacrificed | Discarded | Revealed | Milled | Returned | WasTapped | Removed | Damaged | Countered | WasCast | Drawn | Created deriving (Eq, Enum, Bounded)

-- Numbers ----------------------------------------------------------------------------------------------------

data Range = Range Number (Maybe Number)        -- at least, at most

data Number = Lit Int | X | Negative Number | Times Number Number | Plus Number Number | OrMore Number
  | Count Kind | CountersOn CounterKind Thing | CountersOf CounterKind Player
  | StatOf Stat Thing | Greatest Stat Kind | TotalOf Stat Kind
  | LifeOf Player | LifeGained Player Window | Level | Devotion Status | ManaSpentOn Thing
  | AmountOf Name | LifeLostIn Name | DamagePreventedIn Name | GapNumber Hole

data Stat = Power | Toughness | ManaValue deriving (Eq, Enum, Bounded)
data Order = Less | AtMost | Equal | AtLeast | Greater deriving (Eq, Enum, Bounded)

data CounterKind = PTCounter Number Number | NamedCounter String | AnyCounter

-- Places and times -------------------------------------------------------------------------------------------

data Zone = Hand Player | Library Player | Graveyard Player | AGraveyard | AllGraveyards | SingleGraveyard | Exile | OpeningHand | PartyOf Player | Battlefield [Entering]
  | Top Player | TopAnyOrder Player | FromTop Player Int | Bottom Player | BottomRandom Player | BottomAnyOrder Player | TopOrBottom Player
  | BackOnTop | BackInAnyOrder                  -- of the library the cards are from
  | Among Name | EitherZone [Zone] | AnywhereBut Zone | AnyZone | GapZone Hole
data Entering = EnterTapped | EnterTappedAttacking | EnterTransformed | EnterWithCounters Range CounterKind | EnterAttachedTo Thing | Under Player

data Phase = Upkeep | EndStep | DrawStep | UntapStep | Combat | FirstMain | SecondMain | MainPhase deriving (Eq, Enum, Bounded)
data Whose = YourPhase | EachPhase | NextPhase | YourNextPhase | NextTurnsPhase | EachOpponentsPhase | EachPlayersPhase | EnchantedPlayersPhase | PhaseOfTurn deriving (Eq, Enum, Bounded)

data Window = ThisTurnW | LastTurnW | Ever | ThisWay Name | During Whose Phase

data Duration = Always | NoEnd | ThisTurn | UntilYourNextTurn | UntilEndOfYourNextTurn | OnYourTurns | OnceEachYourTurn | While Condition | ForAsLongAs Condition | GapDuration Hole

-- Events and conditions --------------------------------------------------------------------------------------

-- | What happens to one permanent.
data Happening = Enters | Dies | Attacks | Blocks | LeavesBattlefield | BecomesTapped | BecomesUntapped | BecomesBlocked | TurnedFaceUp | IsDealtDamage | BecomesTarget | AttacksAlone
  | AttacksUnblocked | AttacksSaddled | Mutates | BecomesMonstrous | TappedForMana | EntersUntapped deriving (Eq, Enum, Bounded)

-- | What happens between two.
data Meeting = BlocksThat | BecomesBlockedBy | BlocksOrIsBlockedBy | Exploits deriving (Eq, Enum, Bounded)

data Damage = AnyDamage | CombatDamage | NoncombatDamage deriving (Eq, Enum, Bounded)

data Event = Happens Happening (Object 'Permanent) | Meets Meeting (Object 'Permanent) (Object 'Permanent) | Does Player Act
  | DealsDamage Damage (Maybe Thing) (Maybe Recipient)
  | AttacksThat (Object 'Permanent) Recipient | BecomesTargetOf Thing Player | CountersPut Name Range CounterKind Thing
  | PutInGraveyard Thing (Maybe Player) (Maybe Zone) | LeavesGraveyard Thing Player   -- whose graveyard; from where
  | Begins Whose Phase | BeginsFor Phase Player | EndOfCombat | WhenDone Name | ControlsNone Player Kind
  | DrawsNth Player Int | EachTurn Event | EachTimeThisTurn Event | InThisTurn Event | NextTime Event | FirstTime Event   -- first in a turn
  | DuringTurnOf Event Player | OnlyWhile Event Condition | Either_ [Event]
  | CalledE Name Event                          -- named: its amount is used later
  | GapEvent Hole

data State = YourTurn | NotYourTurn | CitysBlessing | WonFlip | LostFlip | YouAreMonarch | TributeUnpaid deriving (Eq, Enum, Bounded)

data Condition = Not Condition | AllOf Condition Condition | AnyOf Condition Condition | It's State | Compare Number Order Number
  | Done Name | WasDone Thing Done Name | Did Player Act Window | DoesNot Player Act | CantDo Player | SearchedIt Zone Name | NthTimeThisTurn Int
  | Happened (Object 'Permanent) Happening (Maybe Player) Window | SpellWasCast (Object 'Spell) Window
  | Controls Player Thing | HadControl Player Thing | ControlsMore Player Kind Player | HasCards Player Thing | HasMoreCards Player Kind Player
  | ThereAre Thing | IsA Thing Kind | WasA Thing Kind | IsIn Thing Zone | Has_ Thing Range CounterKind | Had_ Thing Range CounterKind | Targets Thing Recipient | TargetsObject Thing Thing
  | WasKicked Thing | WasBargained Thing | WasSpentOn Mana Thing | WasCastFrom Thing Zone | GapCondition Hole

-- Keywords, mana, tokens -------------------------------------------------------------------------------------

data Keyword = Keyword String [KeywordArg] | GapKeyword Hole
data KeywordArg = ForMana Mana | ByNumber Number | For Kind | ByActs [Act] | FromColor Status

newtype Mana = Mana [String]
data ManaMade = Fixed Mana | OneOf [Mana] | AnyColor Number | OneColor Number | Combination Number | Multiplied ManaMade Number
  | Additional ManaMade                         -- as much again: "an additional {G}"

data Token = Token { size :: Maybe (Number, Number), looks :: Kind, title_ :: Maybe String, keywords :: [Keyword], enters :: [Entering], grants :: [Ability] }

-- What is done -----------------------------------------------------------------------------------------------

-- | Acts without an argument.
data Deed = BecomeMonarch | TakeExtraTurn | TemptedByRing | FlipCoin | CommitCrime | WinGame | LoseGame | LoseAnyLife | ManifestDread | CompleteDungeon deriving (Eq, Enum, Bounded)

-- | Acts on a permanent, and on anything.
data Handling = Tap | Untap | TapOrUntap | Regenerate | Transform | Goad | RemoveFromCombat deriving (Eq, Enum, Bounded)
data Dealing = NewTargets | CastFree | CastAsFlash | CastOrCopy | CycleOrDiscard | Cycle | TapForMana | ChangeTarget | AttackWith | ExchangeControl | Reveal | LookAt deriving (Eq, Enum, Bounded)

-- | What a player does.
data Act = PayMana Mana | TapThis | UntapThis | PayLife Number | Loyalty Number | PayEnergy Number | GetEnergy Number
  | Draw Number | Mill Number | GainLife Number | LoseLife Number | LoseHalfLife | GainAnyLife | KeywordAction String (Maybe Number) | Amass String Number | Expend Number | Deed Deed
  | Move Thing Zone (Maybe Zone) | ExileZone Zone | ShuffleInto Zone Zone | Destroy (Object 'Permanent) Bool | Sacrifice (Object 'Permanent) | Discard (Object 'Card) | DiscardHand | Counter (Object 'Spell)
  | Handle Handling (Object 'Permanent) | With Dealing Thing | ExileUntilLeaves Thing | Attach Thing (Object 'Permanent)
  | PutCounters Name Range CounterKind Thing | RemoveCounters Name Range CounterKind Thing | PutCountersOf Thing Thing | DoubleCounters CounterKind Thing
  | GetCounters Name Range CounterKind          -- on the player
  | Distribute Name Range CounterKind Name      -- among those
  | Create Number Token | CreateCopy Number Thing [Change] | Copy Thing [Change] | GetEmblem [Ability] | Cast Thing (Maybe Zone) | Play Thing (Maybe Zone)
  | AddMana ManaMade | Shuffle | SearchLibrary | SearchZones [Zone] | RevealHand | LookAtHand Player
  | LookAtTop Number Player | RevealTop Number Player | ExileTop Number Player | ManifestTop Number Player | RevealUntil Kind | ExileUntil Kind
  | Attack | SkipNext Phase | Choose_ Name Choosable | EitherOf Act Act | GapAct Hole

-- | What one permanent does, without a player.
data Doing = Explores | Connives | AllMustBlock | AllMustBlockNow | EntersPrepared | AssignsDamageAsUnblocked deriving (Eq, Enum, Bounded)

-- | Rules that hold while this is there.
data Standing = NoMaximumHandSize | MayStayTapped | AnyPlayerMayActivate | LookAtTopAnyTime deriving (Eq, Enum, Bounded)

data Fact = Deal Thing Number Recipient | DealDivided Thing Number Among | Fights (Object 'Permanent) (Object 'Permanent) | ItDoes Doing (Object 'Permanent)
  | EntersTapped Thing | EntersWith Thing Name Range CounterKind | EnterAsCopy Thing [Change] | CountersArePut Name Range CounterKind Thing
  | SizeEqual (Object 'Permanent) Number | PowerEqual (Object 'Permanent) Number | ToughnessEqual (Object 'Permanent) Number
  | Prevent Damage (Maybe Thing) (Maybe Recipient)        -- dealt by this, dealt to this
  | PreventToAndBy Damage Thing | PreventNext Number Recipient | PreventThat (Maybe Number) | RedirectNext Number Recipient Recipient
  | ForTurn Fact | StillIs Thing Kind | BecomeLevel Number | Standing Standing | GapFact Hole

-- | Between whom something is divided.
data Among = AmongThose Name | AmongAnyTargets Range

data Flag = CantBlock | CantAttack | CantAttackOrBlock | CantBeBlocked | CantBeCountered | AttacksIfAble | StaysTapped | StaysTappedNext | DoesntUntap | LosesAll | MustBeBlocked | CantBeRegenerated
  | AttacksDespiteDefender | NotLegendary | DamageByToughness | BlocksAdditional | BlocksAnyNumber | NoCombatDamage | CantBeActivated | DoesntUntapNext deriving (Eq, Enum, Bounded)

-- | What changes about something.
data Change = Gets Number Number | BaseSize Number Number | HasKeywords [Keyword] | Loses [Keyword] | Grants Ability | HasAbilitiesOf Thing | Flag Flag
  | CantBeBlockedBy Kind | BlockedOnlyBy Kind | BlockedByAtMost Number | BlocksOnly Kind | CantBlockThat (Object 'Permanent) | MustBlock (Object 'Permanent)
  | CostsLess Mana (Maybe Number) | CostsMore Mana | CostsMorePerTarget Mana | LessToActivate Mana
  | AlsoIs Kind (Maybe (Number, Number)) | Becomes Kind (Maybe (Number, Number)) [Keyword] | BecomesChosen Trait | BecomesCopyOf Thing [Change]
  | Controls_ Thing | May_ Act | Cannot Act | GapChange Hole

data Target = Target Name Range Kind

data Stmt = Act Name Player Act | Fact Name Fact | Choose Name Player Range Kind | May Name Player [Stmt] | If Name Condition [Stmt] [Stmt]
  | EachPlayer Name Kind [Stmt] | Repeat Number [Stmt] | Lasting Name Duration Subject [Change] | Later Name Event [Target] [Stmt] | Replace Name Event [Stmt] | Let Number | Block Name [Stmt]

-- | What a lasting effect is about.
data Subject = About Thing | AboutPlayer Player | AboutThisAbility

-- Abilities --------------------------------------------------------------------------------------------------

data Limit = AsSorcery | OncePerTurn | DuringYourTurn | InStep Whose Phase | BeforeAttackers | OnceOnly | OnlyIf Condition
  | TriggersOnce | DoOnce | SpendOnlyOn Thing | CheaperBy Mana Number | Rule String | GapLimit Hole

-- | `Unread`: an ability that could not be read, with the stage that refused it, why, and its text (`Core.Unread`).
data Form = SpellF | Static | Triggered Event | Activated [Stmt] | KeywordF Keyword | AsEnters | AdditionalCost | AlternativeCost | Chapter String | Unread String [String] String

data Ability = Ability { form :: Form, gate :: [Condition], limits :: [Limit], targets :: [Target], body :: [Stmt], modes :: Maybe (Range, [([Target], [Stmt])]) }

-- For reading.
deriving instance Show (Object p)
deriving instance Show Thing
deriving instance Show Player
deriving instance Show Recipient
deriving instance Show Range
deriving instance Show Number
deriving instance Show Kind
deriving instance Show CounterKind
deriving instance Show Zone
deriving instance Show Entering
deriving instance Show Window
deriving instance Show Event
deriving instance Show Condition
deriving instance Show Keyword
deriving instance Show KeywordArg
deriving instance Show Mana
deriving instance Show ManaMade
deriving instance Show Token
deriving instance Show Act
deriving instance Show Fact
deriving instance Show Among
deriving instance Show Change
deriving instance Show Duration
deriving instance Show Target
deriving instance Show Stmt
deriving instance Show Subject
deriving instance Show Limit
deriving instance Show Form
deriving instance Show Ability
deriving instance Show Stat
deriving instance Show Order
deriving instance Show Status
deriving instance Show Trait
deriving instance Show Choosable
deriving instance Show Done
deriving instance Show Phase
deriving instance Show Whose
deriving instance Show Happening
deriving instance Show Meeting
deriving instance Show Damage
deriving instance Show State
deriving instance Show Deed
deriving instance Show Handling
deriving instance Show Dealing
deriving instance Show Doing
deriving instance Show Standing
deriving instance Show Flag
