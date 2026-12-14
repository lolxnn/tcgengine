-- Abstract syntax of the seed fragment. A function stands for a meaning; wording lives in OracleEng.
-- Nothing here is recursive through a name, a loop or a fixpoint: a term is a finite tree.
abstract Oracle = Lexicon ** {
flags startcat = Unit ;
cat
  Unit ;                    -- one measured unit: a sentence or one keyword of a keyword line
  Ability ;                 -- what a card or player can do: spell effect, triggered, activated, static
  Statement ; Clause ;      -- what happens or holds; a Clause has one subject
  Deed ; Action ;           -- one thing a player does; a sequence of them
  Property ;                -- what holds of objects
  Event ; Trigger ;         -- what happens, as the cause of a triggered ability
  EventPred ;               -- what objects do in an event
  Condition ;
  Cost ; Costs ;
  Objects ; Damageable ;    -- objects picked out; objects or players that can be dealt damage
  TypeName ; Types ; Typed ; Noun ; Kind ;  -- predicates over objects, by syntactic weight
  Attribute ;               -- predicate over objects said before the noun
  Player ;
  Amount ; Count ; Quantity ;  -- numbers: measured ("3 damage"), counted ("three cards"), computed
  Much ;                        -- an amount of life or damage: "3 life", "life equal to …"
  Signed ; PT ; PTChange ;
  Color ; ManaSymbols ; Mana ;
  Keyword ; Keywords ;
  Counter ;                 -- a kind of counter
  Token ;                   -- characteristics of a created token
  Zone ; Step ; Whose ; Phase ;
  Choice ; Restriction ; Choosing ;
  Energy ;
  Ordinal ; Window ;        -- first, second; this turn, last turn
  Done ;                    -- a past action on objects: destroyed, exiled, ...
  Would ;                   -- an event that would happen, in a replacement effect
  Span ;                    -- how long a permission lasts
  DamageSort ; Spread ;
  Posture ;                 -- how something enters: tapped, transformed, attached to ...
  Limit ;                   -- when an ability can be activated
  Stat ; Comparison ;
  Text ;                    -- the sentences of an ability written in quotation marks
  Rounding ;
  Trait ;                   -- what things can share: a color, a name, a creature type
fun
  -- Units
  Say : Ability -> Unit ;
  KeywordUnit : Keyword -> Unit ;
  ModalUnit : Choice -> Unit ;
  ModalTriggered : Trigger -> Choice -> Unit ;
  ModalActivated : Costs -> Choice -> Unit ;
  ClassLevel : Costs -> Amount -> Unit ;

  -- Abilities
  Plain : Statement -> Ability ;
  Triggered : Trigger -> Statement -> Ability ;
  TriggeredIf : Trigger -> Condition -> Statement -> Ability ;
  Activated : Costs -> Statement -> Ability ;
  Restrict : Restriction -> Ability ;
  Continue : Statement -> Ability ;                  -- "Then ...": continues the sentence before
  EnterAsCopy : Kind -> Ability ;
  Otherwise : Statement -> Ability ;                 -- refers to the condition before
  AsEntersMay : Deed -> Ability ;
  AdditionalCost : Deed -> Ability ;                 -- to cast this card
  AsEnters : Choosing -> Ability ;

  -- Statements
  One : Clause -> Statement ;
  And, ThenS : Clause -> Statement -> Statement ;
  If : Condition -> Clause -> Statement ;
  AsLongAs : Condition -> Clause -> Statement ;
  Unless : Condition -> Clause -> Statement ;
  ForAsLongAs : Condition -> Clause -> Statement ;   -- an effect that ends when the condition does
  InsteadIf : Condition -> Clause -> Statement ;
  Replace : Would -> Clause -> Statement ;   -- if it would die, exile it instead
  UnlessDo : Player -> Deed -> Clause -> Statement ;
  DuringYourTurn : Clause -> Statement ;
  WhereX : Clause -> Quantity -> Statement ;

  -- Clauses
  Do : Player -> Action -> Clause ;
  May : Player -> Action -> Clause ;
  MayDuring : Span -> Player -> Deed -> Clause ;
  RatherThanCost : Deed -> Clause ;                  -- an alternative cost for this card
  DealDivided : Objects -> Amount -> Spread -> Clause ;
  PreventTo, PreventBy : DamageSort -> Objects -> Clause ;   -- this turn
  PreventToYou : DamageSort -> Clause ;
  Static : Objects -> Property -> Clause ;
  ThisTurnly : Objects -> Property -> Clause ;       -- until end of turn
  UntilYourNextTurn : Objects -> Property -> Clause ;
  Deal : Objects -> Much -> Damageable -> Clause ;
  MayHave : Player -> Deed -> Clause ;               -- you may have that player do it
  MayHaveDeal : Objects -> Amount -> Damageable -> Clause ;
  EntersTapped, EntersTappedAttacking, EntersPrepared, Explores : Objects -> Clause ;
  EntersWith, EntersTappedWith : Objects -> Objects -> Clause ;         -- with counters on it
  EntersWithEach : Objects -> Objects -> Kind -> Clause ;
  DealEach : Objects -> Amount -> Damageable -> Kind -> Clause ;
  PlayerCant, PlayerCantNow : Player -> Deed -> Clause ;                -- Now: this turn
  Fights : Objects -> Objects -> Clause ;
  Gains : Objects -> Keywords -> Clause ;            -- with no stated end
  StillIs : Objects -> Typed -> Clause ;
  GetEmblem : Text -> Clause ;
  ControlsIt : Player -> Objects -> Clause ;         -- a static change of control
  PlayerHas : Player -> Keywords -> Clause ;
  NoMaximumHandSize : Clause ;
  PreventNext : Amount -> Damageable -> Clause ;     -- this turn
  PreventCombatDamage : Clause ;                     -- all, this turn
  PowerEqual, PTEqual : Objects -> Quantity -> Clause ;

  -- Actions
  Just : Deed -> Action ;
  Then, AndDo : Deed -> Action -> Action ;
  Draw, Mill : Count -> Deed ;
  Discard, TapOrUntap, CastOrCopy, ChooseFrom : Objects -> Deed ;   -- ChooseFrom: "from it", the revealed hand; Refs.hs binds it
  ChooseSome : Amount -> Deed ;                      -- of the things said before, or of modes that follow
  CreateWithAbility : Count -> Token -> Text -> Deed ;
  CreateCopyAttacking : Count -> Objects -> Deed ;
  ExileWith : Objects -> Objects -> Deed ;           -- with counters on it
  AtEndOfCombat : Deed -> Deed ;
  DiscardHand, RevealHand : Deed ;
  Comma : Deed -> Action -> Action ;                 -- reveal it, put it ..., then shuffle
  ForEach : Deed -> Kind -> Deed ;
  AtStep : Deed -> Step -> Deed ;                    -- delayed: at the beginning of the next end step
  PutWithRest : Objects -> Zone -> Zone -> Deed ;    -- these here, the rest there
  PutOnEqual : Kind -> Objects -> Quantity -> Deed ; -- a number of these on it equal to ...
  DrawNth : Ordinal -> Deed ;                        -- one's second card
  RevealUntil, ExileUntil : Kind -> Deed ;           -- from the top of one's library
  Cycle, AttackWith, CastAsFlash : Objects -> Deed ;
  LoseGame, WinGame, CommitCrime : Deed ;
  Search : Objects -> Deed ;                         -- one's own library
  Put, ReturnTo : Objects -> Zone -> Deed ;
  CastFree, Copy, NewTargets : Objects -> Deed ;
  CreateCopy : Count -> Objects -> Deed ;
  GainLife, LoseLife, PayLife : Much -> Deed ;
  MuchOf : Amount -> Much ;
  MuchEqual : Quantity -> Much ;   -- each verb places "equal to …" after its noun
  Destroy, Exile, Tap, Untap, Sacrifice, CounterSpell, Regenerate, Transform, Cast, Play, Reveal : Objects -> Deed ;
  GainControl, GainControlThisTurn : Objects -> Deed ;
  Return : Objects -> Zone -> Zone -> Deed ;       -- which, from, to
  ExileFrom : Objects -> Zone -> Deed ;
  ExileTop, LookAtTop : Count -> Player -> Deed ;
  PutOn, Remove : Objects -> Objects -> Deed ;       -- counters, on or from objects
  CastFrom : Objects -> Zone -> Deed ;
  Create : Count -> Token -> Deed ;
  AddMana : Mana -> Deed ;
  PayMana : ManaSymbols -> Deed ;
  Shuffle, BecomeMonarch, TakeInitiative, TakeExtraTurn, FlipCoin, TemptedByRing : Deed ;
  Skip : Phase -> Deed ;
  RevealTop : Count -> Player -> Deed ;
  Choosing1 : Choosing -> Deed ;
  ChooseTarget : Objects -> Deed ;
  PutOnto : Objects -> Zone -> Zone -> Deed ;        -- which, from, onto
  ExileUntilLeaves : Objects -> Deed ;               -- until ~ leaves the battlefield
  GetEnergy, PayEnergy : Energy -> Deed ;
  GainAnyLife, LoseAnyLife : Deed ;                  -- as events: "whenever you gain life"
  Attack : Deed ;
  Attach : Objects -> Objects -> Deed ;
  Act0 : Action0 -> Deed ;
  ActN : ActionNum -> Amount -> Deed ;

  -- Properties
  Gets : PTChange -> Property ;
  GetsForEach : PTChange -> Kind -> Property ;
  Has : Keywords -> Property ;
  HasAbility : Text -> Property ;
  HasBoth : Keywords -> Text -> Property ;
  Loses : Keywords -> Property ;
  LosesAll : Property ;                              -- all abilities
  Prop3 : Property -> Property -> Property -> Property ;
  AndProp : Property -> Property -> Property ;
  CantBlock, CantAttack, CantAttackOrBlock, CantBeBlocked, CantBeCountered, AttacksIfAble,
    DoesntUntap : Property ;
  CostsLess, CostsMore : ManaSymbols -> Property ;
  CostsLessForEach : ManaSymbols -> Kind -> Property ;
  BasePT : PT -> Property ;
  Becomes : PT -> Noun -> Property ;
  BecomesBase : Noun -> PT -> Property ;
  CantAttackPlayer : Player -> Property ;
  BecomesWith : PT -> Noun -> Keywords -> Property ;
  CantBeBlockedBy, BlocksOnly : Kind -> Property ;
  IsAlso, BecomesAlso : Noun -> Property ;           -- in addition to its other types
  AttacksDespiteDefender : Property ;
  MustBeBlocked, CantBeRegenerated, StaysTapped, StaysTappedNext : Property ;
  CantBeBlockedByMoreThan : Amount -> Property ;

  -- Triggers and events
  When, Whenever : Event -> Trigger ;                -- happens once / may happen again
  AtBeginning : Step -> Trigger ;
  Happens : Objects -> EventPred -> Event ;
  HappensEither : Objects -> EventPred -> EventPred -> Event ;
  Acts : Player -> Deed -> Event ;
  Enters, Dies, Attacks, Blocks, LeavesBattlefield, BecomesTapped, BecomesBlocked,
    TurnedFaceUp, BecomesTarget, IsDealtDamage, BecomesUntapped, ToGraveyardFromAnywhere, AttacksUnblocked : EventPred ;
  UnlocksDoor : Event ;
  BecomesBlockedBy : Objects -> EventPred ;
  IsCast : EventPred ;
  OrEvent : Event -> Event -> Event ;
  EveryTurn : Event -> Event ;                       -- counted anew each turn
  DealsCombatDamage, DealsDamage : Damageable -> EventPred ;
  StepOf : Whose -> Phase -> Step ;
  Your, Each, EachPlayers, EachOpponents, TheNext, YourNext, The : Whose ;
  Upkeep, EndStep, DrawStep, Combat, FirstMain : Phase ;

  -- Conditions
  Controls : Player -> Objects -> Condition ;
  YourTurn, NotYourTurn : Condition ;
  Kicked, RemainsExiled : Objects -> Condition ;
  IsA, WasA : Objects -> Kind -> Condition ;
  IsIn : Objects -> Zone -> Condition ;
  TargetsThat : Objects -> Objects -> Condition ;
  PlayerDoes, PlayerDoesnt : Player -> Condition ;   -- like YouDo, for another player's offer
  AndCond : Condition -> Condition -> Condition ;
  Did, DidNot : Player -> Deed -> Window -> Condition ;      -- any action, in the past
  DidEver : Player -> Deed -> Condition ;
  Happened : Objects -> EventPred -> Window -> Condition ;   -- any event, in the past
  ThisTurnW, LastTurnW : Window ;
  ThereAre : Objects -> Condition ;                          -- any quantity of anything
  HasThings : Player -> Objects -> Condition ;               -- cards in hand, counters
  HasOn : Objects -> Objects -> Condition ;                  -- counters on it
  QAtLeast, QAtMost : Quantity -> Amount -> Condition ;
  MoreLife : Player -> Player -> Condition ;
  FlipWon, FlipLost : Condition ;
  Is : Objects -> Attribute -> Condition ;
  LifeAtMost, LifeAtLeast : Player -> Amount -> Condition ;
  WasSpentOn : ManaSymbols -> Objects -> Condition ;
  SearchedThisWay, CitysBlessing : Condition ;

  -- Costs
  LastCost : Cost -> Costs ;
  MoreCosts : Cost -> Costs -> Costs ;
  PayCost : ManaSymbols -> Cost ;
  TapSelf, UntapSelf : Cost ;
  ActCost : Deed -> Cost ;
  LoyaltyUp, LoyaltyDown : Amount -> Cost ;
  LoyaltyZero : Cost ;

  -- References. Leaves that point at something said before; the grammar leaves them unresolved, and
  -- passes/ binds them. They are typed like what they stand for.
  It, They, TheRest, TheCopy : Objects ;
  TheChosen, TheExiled, TheSacrificed, TheDiscarded, TheRevealed : Noun -> Objects ;           -- often chosen or exiled by another ability
  OfChosenType, OfChosenColor, ExiledWithSelf : Kind -> Kind ;
  ThisWay : Kind -> Done -> Kind ;                   -- destroyed this way
  DestroyedP, ExiledP, SacrificedP, DiscardedP, RevealedP, MilledP, ReturnedP, TappedP : Done ;
  OfThem : Amount -> Objects ;                       -- two of them
  ThatOne, Those : Noun -> Objects ;                 -- that creature, those cards
  ThatPlayer, TheyPlayer : Player ;                  -- "they": one player, gender unknown
  ControllerOf, OwnerOf : Objects -> Player ;
  ThatMuch : Amount ;
  YouDo, YouDont : Condition ;                       -- the action offered just before
  DoneSo : Event ;                                   -- when you do

  -- Objects
  Self : Objects ;
  SelfOr : Kind -> Objects ;                         -- ~ or another ...
  Target, AnotherTarget, UpToOneTarget, A, Another, EachOf, All, Plural,
    Enchanted, Equipped, No : Kind -> Objects ;
  Targets, Some, AtLeast : Amount -> Kind -> Objects ;
  AnyNumber, AnyNumberTargets, UpToOneOther, OneOrTwoTargetsOf : Kind -> Objects ;
  AtMost, Exactly : Amount -> Kind -> Objects ;
  MoreThan : Kind -> Player -> Objects ;             -- more than that player has
  NthOf : Ordinal -> Player -> Noun -> Objects ;     -- your second spell
  First, Second, ThirdO : Ordinal ;
  SelfAndOthers, SelfAndTarget, SelfAndOtherTarget : Kind -> Objects ;
  TargetBoth : Kind -> Kind -> Objects ;
  EachOfThese : Objects -> Objects ;                 -- each of two target creatures
  OneOrOne : Kind -> Kind -> Objects ;               -- a Forest or a Plains
  UpToTargets, UpTo : Amount -> Kind -> Objects ;
  UpToOne : Kind -> Objects ;
  RevealFrom : Objects -> Zone -> Deed ;
  ShuffleInto : Objects -> Zone -> Deed ;
  PayBoth : ManaSymbols -> Amount -> Deed ;          -- mana and life
  LookAtHand : Player -> Deed ;
  LookAt : Objects -> Deed ;
  AnyTarget, PlayerOrPlaneswalker, OpponentOrPlaneswalker : Damageable ;
  EachAndEach : Kind -> Player -> Damageable ;       -- each creature and each player
  ToObjects : Objects -> Damageable ;
  ToPlayer : Player -> Damageable ;

  -- Kinds
  OfType : CardType -> TypeName ;
  OfSubtype : Subtype -> TypeName ;
  Permanent : TypeName ;
  OneType : TypeName -> Types ;
  EitherType : TypeName -> TypeName -> Types ;
  AnyOfThree : TypeName -> TypeName -> TypeName -> Types ;
  Thing, CardOf, SpellOf, TokenOf : Types -> Typed ;  -- "creature", "creature card", "... spell", "... token"
  AlsoType : CardType -> Typed -> Typed ;            -- artifact creature
  AlsoSubtype : Subtype -> Typed -> Typed ;          -- Goblin creature
  TypedNoun : Typed -> Noun ;
  AnyCard, AnySpell, AnyToken : Noun ;
  Which : Attribute -> Noun -> Noun ;
  KindOf : Noun -> Kind ;
  ControlledBy, NotControlledBy : Kind -> Player -> Kind ;
  CastBy : Kind -> Player -> Kind ;                  -- spells you cast
  WithOn : Kind -> Objects -> Kind ;                 -- with counters on it
  Counters : Counter -> Kind ;                       -- counters are countable like objects
  AnyCounters : Kind ;
  OnObject : Kind -> Objects -> Kind ;               -- counters on it
  InHand, CardTypesAmong : Kind -> Kind ;
  BasicTypesAmong : Kind -> Kind ;
  ThatDid : Kind -> EventPred -> Window -> Kind ;    -- that died this turn
  Named : Kind -> String -> Kind ;
  OwnedBy : Kind -> Player -> Kind ;
  Targeting : Kind -> Objects -> Kind ;              -- a spell that targets ~
  Compared : Kind -> Stat -> Comparison -> Quantity -> Kind ;
  PowerS, ToughnessS, ManaValueS : Stat ;
  LessThan, AtMostC, EqualTo, GreaterThan, AtLeastC : Comparison ;
  InPlay : Kind -> Kind ;                            -- on the battlefield
  AttachedTo : Kind -> Objects -> Kind ;
  OfTheirChoice : Kind -> Kind ;                     -- chosen by the player who acts
  With : Kind -> Keywords -> Kind ;
  Without : Kind -> Keyword -> Kind ;
  InZone : Kind -> Zone -> Kind ;
  StatAtLeast, StatAtMost, StatIs : Kind -> Stat -> Amount -> Kind ;

  -- Attributes
  OfColor, NonColor : Color -> Attribute ;
  OrColor : Color -> Color -> Attribute ;
  AndColor : Color -> Color -> Attribute ;
  NonType : CardType -> Attribute ;
  NonSubtype : Subtype -> Attribute ;
  SuperAttr, NonSuper : Supertype -> Attribute ;
  Other, Commander, Historic, FaceDown,
    Tapped, Untapped, Attacking, Blocking, AttackingOrBlocking, Nontoken, Colorless, Multicolored : Attribute ;
  White, Blue, Black, Red, Green : Color ;

  -- Players
  AllPlayers, EnchantedPlayer, DefendingPlayer, EachOtherPlayer, YouP, EachPlayer, EachOpponent, TargetPlayer, TargetOpponent, AnOpponent, APlayer, YourOpponents : Player ;

  -- Numbers
  Lit : Int -> Amount ;
  X : Amount ;
  NumberOf : Kind -> Quantity ;
  Greatest, Total : Stat -> Kind -> Quantity ;
  StatOf : Stat -> Objects -> Quantity ;
  Value : Amount -> Quantity ;
  Single : Count ;
  Many : Amount -> Count ;
  Equal : Quantity -> Count ;            -- "cards equal to …", "a number of tokens equal to …": each verb places the words
  Plus, Minus : Amount -> Signed ;
  Change : Signed -> Signed -> PTChange ;
  Size : Amount -> Amount -> PT ;

  -- Mana
  Symbol : ManaSymbol -> ManaSymbols ;
  Generic : Int -> ManaSymbols ;
  Symbols : ManaSymbol -> ManaSymbols -> ManaSymbols ;
  Generics : Int -> ManaSymbols -> ManaSymbols ;
  Fixed : ManaSymbols -> Mana ;
  EitherMana : ManaSymbols -> ManaSymbols -> Mana ;
  ThreeMana : ManaSymbols -> ManaSymbols -> ManaSymbols -> Mana ;
  AnyColor, AnyOneColor, OfTheChosenColor, AnyCombination : Amount -> Mana ;           -- N mana of any color / any one color

  -- Keywords, counters, tokens
  Simple : Keyword0 -> Keyword ;
  KwCost : KeywordCost -> ManaSymbols -> Keyword ;
  KwDash : KeywordCost -> Costs -> Keyword ;         -- "Ward—Discard a card."
  KwNum : KeywordNum -> Amount -> Keyword ;
  KwNumCost : KeywordNumCost -> Amount -> ManaSymbols -> Keyword ;
  Enchant : Kind -> Keyword ;
  EnchantPlayer, ProtectionOfChoice : Keyword ;
  AffinityFor : Kind -> Keyword ;
  ProtectionFromKind : Kind -> Keyword ;
  ProtectionFrom : Color -> Keyword ;
  ProtectionFromBoth : Color -> Color -> Keyword ;
  KwOne : Keyword -> Keywords ;
  KwTwo : Keyword -> Keyword -> Keywords ;
  KwThree : Keyword -> Keyword -> Keyword -> Keywords ;
  NamedCounter : CounterKind -> Counter ;
  PTCounter : PTChange -> Counter ;
  TokenLike : Noun -> Token ;
  TokenSized : PT -> Noun -> Token ;
  TokenWith : Token -> Keywords -> Token ;
  TokenSizedTapped : PT -> Noun -> Token ;
  TokenNamed : Token -> String -> Token ;

  -- Zones
  Battlefield, AGraveyard, Exiled, OnTop, BackInAnyOrder : Zone ;
  Under : Player -> Zone ;                           -- the battlefield under that player's control
  Entering : Posture -> Zone ;
  EnteringUnder : Posture -> Player -> Zone ;
  TappedIn, TransformedIn, TappedAttackingIn : Posture ;
  AttachedIn : Objects -> Posture ;
  GraveyardOf, HandOf, LibraryOf, TopOf, BottomOf, BottomRandom, BottomAnyOrder : Player -> Zone ;

  -- Choices and restrictions
  ChooseOneOrBoth, ChooseOneOrMore : Choice ;
  Choose : Amount -> Choice ;
  TriggersOnce, DoOnceEachTurn : Restriction ;
  WouldHappen, WouldHappenNow : Objects -> EventPred -> Would ;         -- Now: this turn
  WouldDo : Player -> Deed -> Would ;
  ToGraveyardOf : Player -> EventPred ;
  UnderControl : EventPred -> Player -> EventPred ;
  BlocksThat : Objects -> EventPred ;
  BecomesTargetOf : Player -> EventPred ;            -- of their spell or ability
  SpendOnlyOn : Objects -> Restriction ;             -- this mana, to cast them
  Activate : Limit -> Restriction ;
  ActivateBoth : Limit -> Limit -> Restriction ;
  AsSorcery, OnceEachTurn, OnceOnly, InYourTurn : Limit ;
  InStep : Step -> Limit ;
  WhenTrue : Condition -> Limit ;
  ThisTurnSpan, NextTurnSpan : Span ;
  AnyDamage, CombatDamage : DamageSort ;
  AnyTargets, OneOrTwoTargets, UpToThreeTargets : Spread ;
  AmongObjects : Objects -> Spread ;
  AColor, ACardType, ACreatureType, AnOpponentChosen, APlayerChosen, ACardName : Choosing ;
  OneEnergy : Energy ;
  MoreEnergy : Energy -> Energy ;

  -- Combinations (report 6)
  -- Relations and sets
  BothAttr : Attribute -> Attribute -> Attribute ;
  OtherThan : Kind -> Objects -> Kind ;
  BlockingThat : Kind -> Objects -> Kind ;
  BlockedBy : Kind -> Objects -> Kind ;
  ThatIs : Kind -> Attribute -> Kind ;
  WithGreatest : Kind -> Stat -> Kind -> Kind ;
  TotalAtMost : Kind -> Stat -> Amount -> Kind ;
  TotalAtLeast : Kind -> Stat -> Amount -> Kind ;
  Sharing : Kind -> Trait -> Objects -> Kind ;
  SameAs : Kind -> Trait -> Objects -> Kind ;
  Differing : Kind -> Trait -> Kind ;
  DamagedBy : Kind -> Objects -> Window -> Kind ;
  AtRandom : Kind -> Kind ;
  SingleTarget : Kind -> Kind ;
  OfTraitChoice : Kind -> Trait -> Kind ;
  ColorsAmong : Kind -> Kind ;
  DamagedP : Done ;
  RemovedP : Done ;
  ColorT : Trait ;
  NameT : Trait ;
  CreatureTypeT : Trait ;
  CardTypeT : Trait ;
  BasicTypeT : Trait ;
  PowerT : Trait ;
  ManaValueT : Trait ;
  ActivatedAbility : Noun ;
  TriggeredAbility : Noun ;
  AnyAbility : Noun ;
  SpellOrAbility : Noun ;
  SpellOrPermanent : Noun ;
  Source : Noun ;
  PreparedA : Attribute ;
  EquippedA : Attribute ;
  EnchantedA : Attribute ;
  SaddledA : Attribute ;
  MonstrousA : Attribute ;
  -- Amounts
  Twice : Quantity -> Quantity ;
  PlusQ : Amount -> Quantity -> Quantity ;
  Devotion : Color -> Quantity ;
  LifeGained : Player -> Window -> Quantity ;
  LifeLost : Player -> Window -> Quantity ;
  LifeTotalOf : Player -> Quantity ;
  ManyOrMore : Amount -> Count ;
  OneMore : Count ;
  -- Events
  AttacksAlone : EventPred ;
  AttacksSaddled : EventPred ;
  Mutates : EventPred ;
  BecomesMonstrous : EventPred ;
  TappedForMana : EventPred ;
  Exploits : Objects -> EventPred ;
  BecomesAttached : Objects -> EventPred ;
  AttacksThat : Damageable -> EventPred ;
  LeavesGraveyardOf : Player -> EventPred ;
  ToGraveyardOfFrom : Player -> Zone -> EventPred ;
  ToGraveyardOfAnywhere : Player -> EventPred ;
  ArePutOn : Objects -> EventPred ;
  While : Event -> Condition -> Event ;
  FirstTime : Event -> Event ;
  InTurnOf : Event -> Player -> Event ;
  WithinTurn : Event -> Event ;
  NextDo : Player -> Deed -> Event ;
  ControlsNone : Player -> Kind -> Event ;
  TapForMana : Objects -> Deed ;
  CycleOrDiscard : Objects -> Deed ;
  -- Conditions
  SharesWith : Objects -> Trait -> Objects -> Condition ;
  QCompared : Quantity -> Comparison -> Quantity -> Condition ;
  HaveTotal : Objects -> Stat -> Amount -> Condition ;
  IsMonarch : Player -> Condition ;
  WasCastFrom : Objects -> Zone -> Condition ;
  IsntA : Objects -> Kind -> Condition ;
  Remains : Objects -> Attribute -> Condition ;
  RemainsInPlay : Objects -> Condition ;
  IsInPlay : Objects -> Condition ;
  ControlsNot : Player -> Objects -> Condition ;
  HadOn : Objects -> Objects -> Condition ;
  OrCond : Condition -> Condition -> Condition ;
  Bargained : Objects -> Condition ;
  TributeUnpaid : Condition ;
  CompleteDungeon : Deed ;
  -- Statements and clauses
  ForEachPlayer : Player -> Clause -> Statement ;
  ForEachThing : Kind -> Clause -> Statement ;
  NextTime : Would -> Clause -> Statement ;
  PreventThat : Would -> Statement ;
  NextTimePrevent : Would -> Statement ;
  WouldDoNow : Player -> Deed -> Would ;
  DamageWould : DamageSort -> Damageable -> Would ;
  ThisTurnWhenever : Event -> Statement -> Statement ;
  DuringOthersTurns : Clause -> Statement ;
  DealTwo : Objects -> Amount -> Damageable -> Amount -> Damageable -> Clause ;
  MayHaveBe : Objects -> Property -> Clause ;
  LifeBecomes : Player -> Quantity -> Clause ;
  AllMustBlock : Objects -> Clause ;
  AllMustBlockNow : Objects -> Clause ;
  MayExert : Objects -> Clause ;
  EnterAsCopyExcept : Kind -> Property -> Ability ;
  -- Deeds
  CreateCopyExcept : Count -> Objects -> Property -> Deed ;
  CopyExcept : Objects -> Property -> Deed ;
  Amass : Subtype -> Amount -> Deed ;
  ManifestDread : Deed ;
  ManifestTop : Count -> Player -> Deed ;
  SearchBoth : Objects -> Deed ;
  ExileZone : Zone -> Deed ;
  ShuffleZone : Zone -> Zone -> Deed ;
  ShuffleFrom : Objects -> Zone -> Zone -> Deed ;
  ChangeTarget : Objects -> Deed ;
  ExchangeControl : Objects -> Deed ;
  AddManaEqual : ManaSymbols -> Quantity -> Deed ;
  OrDeed : Deed -> Deed -> Deed ;
  GetCounters : Objects -> Deed ;
  -- Properties
  IsSized : PT -> Noun -> Property ;
  NotLegendary : Property ;
  BecomesCopy : Objects -> Property ;
  BecomesCopyExcept : Objects -> Property -> Property ;
  BecomesAttr : Attribute -> Property ;
  BecomesTrait : Trait -> Property ;
  BlocksAdditional : Property ;
  CantBeTarget : Kind -> Property ;
  BlockedOnlyBy : Kind -> Property ;
  AndLocked : Property -> Property ;
  NoCombatDamage : Property ;
  DamageAsUnblocked : Property ;
  DamageByToughness : Property ;
  CantAttackYouOrWalkers : Property ;
  LessToActivate : ManaSymbols -> Property ;
  MoreToActivate : ManaSymbols -> Property ;
  LessToActivateForEach : ManaSymbols -> Kind -> Property ;
  -- Objects, players, places
  ThisAbility : Objects ;
  AbilitiesOf : Kind -> Objects ;
  Additional : Kind -> Objects ;
  SelfAndAtLeast : Amount -> Kind -> Objects ;
  OneAndOne : Kind -> Kind -> Objects ;
  YourChoiceOf : Kind -> Kind -> Objects ;
  EachTwo : Kind -> Kind -> Damageable ;
  EachOfUpTo : Amount -> Damageable ;
  YouAnd : Player -> Player ;
  AllGraveyards : Zone ;
  SingleGraveyard : Zone ;
  PartyOf : Player -> Zone ;
  TopAnyOrder : Player -> Zone ;
  CountersIn : Objects -> Posture ;
  UnderWith : Player -> Posture -> Zone ;
  KwChoice : Keyword -> Keyword -> Keywords ;
  KwChoice3 : Keyword -> Keyword -> Keyword -> Keywords ;
  SpliceOnto : Kind -> ManaSymbols -> Keyword ;
  CraftWith : Kind -> ManaSymbols -> Keyword ;
  SecondMain : Phase ;
  DeclareAttackers : Phase ;
  EnchantedPlayers : Whose ;
  StepOfPlayer : Phase -> Player -> Step ;
  CastOnly : Limit -> Restriction ;
  CastOnlyBoth : Limit -> Limit -> Restriction ;
  BeforeAttackers : Limit ;
  -- Texts inside quotation marks
  LastSentence : Ability -> Text ;
  MoreText : Ability -> Text -> Text ;
  HasTwo : Text -> Text -> Property ;
  CreateWithBoth : Count -> Token -> Keywords -> Text -> Deed ;
  -- Statements
  IfAnd : Condition -> Clause -> Statement -> Statement ;
  IfThen : Condition -> Clause -> Statement -> Statement ;
  AndTrigger : Trigger -> Trigger -> Trigger ;
  AdditionalCostMay : Deed -> Ability ;
  EnterAsCopyOf : Objects -> Ability ;
  EnterAsCopyOfExcept : Objects -> Property -> Ability ;
  MayAnd : Player -> Deed -> Deed -> Clause ;
  RedirectNext : Amount -> Damageable -> Damageable -> Clause ;
  RedirectAll : DamageSort -> Damageable -> Damageable -> Clause ;
  PreventAlways : DamageSort -> Damageable -> Clause ;
  PreventAlwaysBy : DamageSort -> Objects -> Clause ;
  PreventSome : Would -> Amount -> Statement ;
  DealSame : Objects -> Amount -> Clause ;
  EntersWithEqual : Objects -> Kind -> Quantity -> Clause ;
  EscapesWith : Objects -> Objects -> Clause ;
  ToughnessEqual : Objects -> Quantity -> Clause ;
  ExtraCombat : Clause ;
  ExtraCombatMain : Clause ;
  OnceInYourTurns : Span ;
  OnEachYourTurn : Span ;
  -- Objects, kinds, places
  Among : Objects -> Zone ;
  TheOnes : Kind -> Objects ;
  TheMany : Done -> Noun -> Objects ;
  OfThose : Amount -> Noun -> Objects ;
  MoreOf : Amount -> Kind -> Objects ;
  YourCommander : Objects ;
  CommanderN : Noun ;
  CountersOf : Objects -> Objects ;
  AnAbilityOf : Objects -> Objects ;
  TopOfGraveyard : Player -> Objects ;
  OfYourChoice : Kind -> Kind ;
  OfThatType : Kind -> Kind ;
  DoneBy : Kind -> Player -> Done -> Window -> Kind ;
  TargetingPlayer : Kind -> Player -> Kind ;
  TargetingPlayerOr : Kind -> Player -> Objects -> Kind ;
  ColorsSpent : Objects -> Kind ;
  TimesKicked : Objects -> Kind ;
  DamagePrevented : Kind ;
  DifferentlyNamed : Attribute ;
  ModifiedA : Attribute ;
  UnblockedA : Attribute ;
  GoadedA : Attribute ;
  CastP : Done ;
  DrawnP : Done ;
  CounteredP : Done ;
  CreatedP : Done ;
  ThisWayW : Window ;
  DuringW : Step -> Window ;
  MainPhase : Phase ;
  UntapStep : Phase ;
  TopOrBottom : Player -> Zone ;
  FromTheTop : Player -> Ordinal -> Zone ;
  AnywhereBut : Zone -> Zone ;
  OpeningHand : Zone ;
  AnyOtherTarget : Damageable ;
  OrAPlayer : Objects -> Damageable ;
  PlayerAnd : Player -> Objects -> Damageable ;
  AnyPlayer : Player ;
  OneOfOpponents : Player ;
  YourTeam : Player ;
  -- Amounts
  PlusA : Amount -> Amount -> Amount ;
  OpponentsYouHave : Quantity ;
  OpponentsAttacked : Window -> Quantity ;
  ManaSpent : Objects -> Quantity ;
  LifeLostThisWay : Quantity ;
  DamageThisWay : Quantity ;
  ExtraManaOf : ManaSymbols -> Mana ;
  ExtraAnyColor : Amount -> Mana ;
  AnyTypeFrom : Amount -> Objects -> Mana ;
  NoncombatDamage : DamageSort ;
  RoundedUp : Rounding ;
  RoundedDown : Rounding ;
  -- Events and conditions
  DealsAny : DamageSort -> EventPred ;
  DealsNoncombat : Damageable -> EventPred ;
  ConnivesE : EventPred ;
  TransformsInto : Objects -> EventPred ;
  PutThereFrom : Zone -> EventPred ;
  ExiledFromE : Zone -> EventPred ;
  ToAGraveyard : EventPred ;
  BecomesLevel : Amount -> EventPred ;
  Causes : Objects -> Player -> Deed -> Event ;
  OnThisWay : Event -> Event ;
  DoneNow : Objects -> Done -> Condition ;
  PairedC : Objects -> Objects -> Condition ;
  AttachedC : Objects -> Objects -> Condition ;
  ResolvedNth : Ordinal -> Condition ;
  HadControl : Player -> Objects -> Condition ;
  CantDo : Player -> Condition ;
  DoesNot : Player -> Deed -> Condition ;
  OpponentsAtLeast : Amount -> Condition ;
  YouAreMonarch : Condition ;
  -- Deeds
  GainAtLeast : Amount -> Deed ;
  LoseAtLeast : Amount -> Deed ;
  LoseHalf : Rounding -> Deed ;
  MillHalf : Rounding -> Deed ;
  CreateTappedCopy : Count -> Objects -> Deed ;
  CreateAttacking : Count -> Token -> Deed ;
  UntapMoreThan : Amount -> Kind -> Deed ;
  CastFreeFrom : Objects -> Zone -> Deed ;
  PlayFree : Objects -> Deed ;
  PlayFrom : Objects -> Zone -> Deed ;
  FullyUnlock : Objects -> Deed ;
  DoubleNumber : Kind -> Deed ;
  Expend : Amount -> Deed ;
  PayEnergyN : Amount -> Deed ;
  SkipTurn : Deed ;
  Goad : Objects -> Deed ;
  Connive : Deed ;
  Distribute : Objects -> Spread -> Deed ;
  TopRevealed : Deed ;
  RemoveFromCombat : Objects -> Deed ;
  RemoveAmong : Objects -> Kind -> Deed ;
  ActivateAn : Objects -> Deed ;
  NewTarget : Objects -> Deed ;
  BeginWith : Objects -> Deed ;
  Descend : Deed ;
  -- Properties
  IsType : Noun -> Property ;
  BecomesType : Noun -> Property ;
  IsWithBase : Noun -> PT -> Property ;
  IsProp : Attribute -> Property ;
  BecomesStill : PT -> Noun -> Typed -> Property ;
  GetsMore : PTChange -> Property ;
  HasAbilitiesOf : Objects -> Property ;
  CostsMoreEachTarget : ManaSymbols -> Property ;
  CantBlockIt : Objects -> Property ;
  CantAttackAlone : Property ;
  CantAttackOrBlockAlone : Property ;
  BlocksAnyNumber : Property ;
  -- Keywords and restrictions
  Prototype : ManaSymbols -> PT -> Keyword ;
  ChooseBackground : Keyword ;
  ProtectionChosenColor : Keyword ;
  ProtectionChosenPlayer : Keyword ;
  ProtectionEverything : Keyword ;
  HexproofFrom : Color -> Keyword ;
  ChooseNew : Amount -> Choice ;
  SameModeAgain : Restriction ;
  TwiceEachTurn : Restriction ;
  SpendOnBoth : Objects -> Objects -> Restriction ;
  PutOnBoth : Objects -> Objects -> Objects -> Objects -> Deed ;
  IfWhere : Condition -> Clause -> Quantity -> Statement ;
  Occurs : Objects -> EventPred -> Clause ;
  PreventToAndBy : DamageSort -> Objects -> Clause ;
  PreventToAndByNow : DamageSort -> Objects -> Clause ;
  MayHaveFight : Objects -> Objects -> Clause ;
  BaseBecomes : Objects -> Stat -> Quantity -> Clause ;
  InsteadOfPut : Deed -> Objects -> Zone -> Deed ;
  InsteadOfAnywhere : Deed -> Objects -> Deed ;
  TheRestOf : Done -> Objects ;
  PutOntoRest : Objects -> Zone -> Zone -> Zone -> Deed ;
  IsSizedAlso : PT -> Noun -> Property ;
  BecomesSizedAlso : PT -> Noun -> Property ;
  MinusQ : Amount -> Quantity -> Quantity ;
  DoubleThat : Amount ;
  EffectKeeps : Objects -> Restriction ;
  AsYouCast : Condition -> Condition ;
  CastMoreThan : Amount -> Kind -> Deed ;
  AndAll : Objects -> Kind -> Objects ;
  AndEachOther : Objects -> Kind -> Objects ;
  CreateThose : Amount -> Noun -> Deed ;
  UpToOfThose : Amount -> Noun -> Objects ;
  DiscardEqual : Quantity -> Deed ;
  Lesser : Kind -> Stat -> Kind ;
  StatCompares : Objects -> Stat -> Comparison -> Quantity -> Condition ;
  StatLow : Objects -> Stat -> Amount -> Condition ;
  StatHigh : Objects -> Stat -> Amount -> Condition ;
  ForEachOf : Deed -> Objects -> Deed ;
  TraitsOf : Trait -> Objects -> Objects ;
  SearchOf : Player -> Objects -> Deed ;
  Both : Noun -> Objects ;
  BlocksIfAble : Objects -> Property ;
  OneToThreeTargetsOf : Kind -> Objects ;
  NextTurns : Whose ;
  HeldBy : Kind -> Player -> Kind ;
  ShuffleHandAndGraveyard : Deed ;
  KwEither : Keyword -> Keyword -> Keywords ;
  DoesntUntapNext : Property ;
  SkipNext : Phase -> Deed ;
  HappenedEither : Objects -> EventPred -> EventPred -> Window -> Condition ;
  DidntHappen : Objects -> EventPred -> Window -> Condition ;
  ActAny : ActionNum -> Deed ;
  PayAnyLife : Deed ;
  PayAnyMana : ManaSymbols -> Deed ;
  PayAnyEnergy : Deed ;
  KickedA : Attribute ;
  PlayerDealt : Player -> Window -> Condition ;
  DamageWouldNow : DamageSort -> Damageable -> Would ;
  Champion : Kind -> Keyword ;
  ControlledThen : Kind -> Player -> Kind ;
  EntersUntapped : EventPred ;
  IsCreated : EventPred ;
  PlayerOr : Player -> Objects -> Damageable ;
  MaxHandReduced : Amount -> Clause ;
  ManaFromSpent : Kind -> Objects -> Condition ;

  -- Idioms: wording that covers a whole sentence and is not composed
  IdiomMayStayTapped, IdiomLookAtTopAnyTime, IdiomDrawNextUpkeep, IdiomAnyPlayerMayActivate, IdiomMayBeCommander : Ability ;
}
