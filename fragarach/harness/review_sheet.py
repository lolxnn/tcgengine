"""A page for a human reader: random parsed sentences of the work set, with what the grammar understood in
plain words. `review_sheet.py [seed]` writes build/review.html. One sentence per slot pattern, so frequent
wordings do not fill the sample; half of the items contain references.

The explanation is made from the tree alone, never from the card text, so that errors stay visible."""
import collections, html, json, os, random, re, sys
from common import BUILD
from lexicon import LIST
from oracle_text import Words
from patterns import Slots

N = 24
SKIP = {'Say', 'One', 'Just', 'KindOf', 'TypedNoun', 'Thing', 'OneType', 'OfType', 'OfSubtype', 'KeywordUnit', 'KwOne', 'Simple', 'LastCost',
        'PayCost', 'ActCost', 'ToObjects', 'ToPlayer', 'Fixed', 'OfColor', 'SuperAttr', 'NamedCounter', 'Plain', 'TokenLike', 'Lit', 'Symbol', 'Choosing1', 'OneEnergy'}
# {0}, {1}: the arguments
SAY = {
    'Self': 'this card', 'YouP': 'you', 'X': 'X', 'It': '⟦it⟧', 'They': '⟦they⟧', 'TheyPlayer': '⟦that player⟧', 'ThatPlayer': '⟦that player⟧', 'ThatMuch': '⟦that many⟧',
    'ThatOne': '⟦that {0}⟧', 'Those': '⟦those: {0}⟧', 'YouDo': '⟦you did it⟧', 'YouDont': 'NOT ⟦you did it⟧', 'DoneSo': '⟦you did it⟧', 'AmongThem': '⟦those cards⟧',
    'OfThem': '{0} of ⟦them⟧', 'TheRest': 'the remaining ones', 'TheCopy': 'the copy',
    'Target': 'one target [{0}]', 'AnotherTarget': 'one other target [{0}]', 'UpToOneTarget': 'zero or one target [{0}]', 'A': 'one [{0}], not targeted', 'Another': 'one other [{0}], not targeted',
    'EachOf': 'every [{0}]', 'All': 'every [{0}]', 'Plural': 'every [{0}]', 'Enchanted': 'the {0} this is attached to',
    'Equipped': 'the {0} this is attached to', 'No': 'no [{0}]', 'Targets': '{0} targets [{1}]', 'UpToTargets': 'up to {0} targets [{1}]', 'UpTo': 'up to {0} of [{1}]', 'UpToOne': 'zero or one [{0}]',
    'Some': '{0} of [{1}]', 'AtLeast': '{0} or more of [{1}]', 'SelfOr': 'this card, or any other [{0}]', 'AnyTarget': 'any target',
    'ControlledBy': '{0}, controlled by {1}', 'NotControlledBy': '{0}, not controlled by {1}', 'CastBy': '{0}, cast by {1}', 'With': '{0}, having {1}', 'Without': '{0}, lacking {1}', 'InZone': '{0}, located in {1}',
    'Which': '{0} {1}', 'EitherType': '{0} or {1}', 'AnyOfThree': '{0} or {1} or {2}', 'CardOf': '{0} card', 'SpellOf': '{0} spell', 'TokenOf': '{0} token', 'AlsoType': '{0} + {1}', 'AlsoSubtype': '{0} + {1}',
    'Do': '{0}: {1}', 'May': '{0} may choose to: {1}', 'Static': '{0} → {1} (for as long as this applies)', 'ThisTurnly': '{0} → {1} (this turn only)', 'UntilYourNextTurn': '{0} → {1} (until your next turn)', 'Gains': '{0} → gains {1} (no end stated)',
    'Deal': '{0} deals {1} damage to {2}', 'DealEqual': '{0} deals damage to {2}; amount = {1}', 'And': '{0}; AND {1}', 'If': 'ONLY IF {0}: {1}', 'AsLongAs': 'WHILE {0}: {1}', 'Unless': '{1}, EXCEPT IF {0}', 'UnlessDo': '{2}, EXCEPT IF {0} does this: {1}',
    'DuringYourTurn': 'WHILE it is your turn: {0}', 'WhereX': '{0}; X = {1}', 'Then': '{0}; THEN {1}', 'Comma': '{0}; THEN {1}', 'AndDo': '{0}; AND {1}', 'ForEach': '{0}, once for each [{1}]', 'AtStep': '{0}, but later: when {1} begins',
    'When': '{0}', 'Whenever': '{0}', 'Happens': '{0} {1}', 'HappensEither': '{0} {1}, or {2}', 'Acts': '{0}: {1}', 'AtBeginning': '{0} begins', 'StepOf': '{0} {1}',
    'Gets': 'power/toughness change {0}', 'GetsForEach': 'power/toughness change {0} for each [{1}]', 'Has': 'has {0}', 'HasAbility': 'has this ability: « {0} »', 'AndProp': '{0} and {1}', 'KwTwo': '{0} and {1}', 'KwThree': '{0} and {1} and {2}',
    'Change': '{0}/{1}', 'Size': '{0}/{1}', 'Plus': '+{0}', 'Minus': '-{0}', 'Generic': '{{{0}}}', 'Generics': '{{{0}}}{1}', 'Symbols': '{0}{1}', 'Single': 'one', 'Many': '{0}', 'MoreCosts': '{0}, and {1}',
    'PTCounter': '{0}', 'Create': 'create {0} × token: {1}', 'TokenSized': '{0} {1}', 'TokenWith': '{0}, having {1}',
    'Search': 'search own library for {0}', 'Put': 'put {0} into: {1}', 'ReturnTo': 'return {0} to: {1}', 'Return': 'return {0}, from {1}, to: {2}', 'ControllerOf': 'the controller of {0}',
    'NumberOf': 'how many [{0}]', 'GraveyardOf': "{0}'s graveyard", 'HandOf': "{0}'s hand", 'LibraryOf': "{0}'s library", 'Controls': '{0} controls {1}',
    'CounterSpell': 'counter (cancel) {0}', 'CastFree': 'cast {0} for free', 'IsA': '{0} is a {1}', 'StillIs': '{0} remains also a {1}', 'TapSelf': 'tap this card', 'CantBeRegenerated': 'cannot be regenerated', 'Draw': 'draw {0} card(s)', 'Mill': 'mill {0} card(s)',
    'ExileTop': "exile the top {0} card(s) of {1}'s library", 'LookAtTop': "look at the top {0} card(s) of {1}'s library", 'RevealTop': "reveal the top {0} card(s) of {1}'s library", 'RevealFrom': 'reveal {0} from {1}',
    'GainLife': 'gain {0} life', 'LoseLife': 'lose {0} life', 'PayLife': 'pay {0} life', 'DealsCombatDamage': 'deals combat damage to {0}', 'DealsDamage': 'deals damage to {0}', 'CostsLess': 'costs {0} less', 'EntersTapped': '{0} enters tapped',
    'EntersWith': '{0} enters with {1} on it', 'Fights': '{0} fights {1}', 'CreateCopy': 'create {0} token(s) copying {1}', 'AnyCard': 'card', 'AnySpell': 'spell', 'AnyToken': 'token', 'AddMana': 'add mana {0}',
    'AnyColor': '{0} of any color', 'KwCost': '{0} (cost {1})', 'KwNum': '{0} {1}', 'GainControl': 'gain control of {0}', 'GainControlThisTurn': 'gain control of {0} (this turn only)', 'OfTheirChoice': '{0}, chosen by that player',
    'Counters': '{0} counter', 'AnyCounters': 'counter of any kind', 'OnObject': '{0} on {1}', 'WithOn': '{0}, having {1} on it', 'PutOn': 'put {0} on {1}', 'Remove': 'remove {0} from {1}', 'PutOnEqual': 'put [{0}] on {1}; how many = {2}',
    'EntersTappedWith': '{0} enters tapped with {1}', 'EntersWithEach': '{0} enters with {1}, once for each [{2}]', 'DealEach': '{0} deals {1} damage to {2}, once for each [{3}]', 'PlayerCant': '{0} cannot: {1}', 'PlayerCantNow': '{0} cannot (this turn): {1}', 'MayHave': 'you may choose: {0} does this: {1}',
    'DrawNth': 'draw own {0} card', 'NthOf': "{1}'s {0} [{2}]", 'First': 'first', 'Second': 'second', 'ThirdO': 'third', 'EveryTurn': '{0} (counted anew each turn)', 'OrEvent': '{0} OR {1}', 'IsCast': 'is cast',
    'AndCond': '{0} AND {1}', 'Did': '{0} did this {2}: {1}', 'DidNot': '{0} did NOT do this {2}: {1}', 'DidEver': '{0} did this: {1}', 'Happened': 'it happened {2} that {0} {1}', 'ThisTurnW': 'this turn', 'LastTurnW': 'last turn',
    'ThereAre': 'there is/are {0}', 'HasThings': '{0} has {1}', 'HasOn': '{0} has {1} on it', 'QAtLeast': '{0} is at least {1}', 'QAtMost': '{0} is at most {1}', 'MoreLife': '{0} has more life than {1}', 'LifeAtLeast': '{0} has {1} or more life', 'LifeAtMost': '{0} has {1} or less life',
    'AtMost': '{0} or fewer [{1}]', 'Exactly': 'exactly {0} [{1}]', 'MoreThan': 'more [{0}] than {1} has', 'SelfAndOthers': 'this card and the other [{0}]', 'SelfAndTarget': 'this card and one target [{0}]', 'SelfAndOtherTarget': 'this card and zero or one other target [{0}]', 'TargetBoth': 'one target [{0}] and one target [{1}]',
    'InHand': '{0} in hand', 'CardTypesAmong': 'different card type among [{0}]', 'BasicTypesAmong': 'different basic land type among [{0}]', 'ThatDid': '{0} that did this {2}: {1}', 'StatAtLeast': '{0}, {1} ≥ {2}', 'StatAtMost': '{0}, {1} ≤ {2}', 'StatIs': '{0}, {1} = {2}',
    'Greatest': 'the greatest {0} among [{1}]', 'Total': 'the total {0} of [{1}]', 'StatOf': '{0} of {1}', 'Value': '{0}', 'WouldHappen': '{0} would {1}', 'WouldHappenNow': '{0} would {1} this turn', 'WouldDo': '{0} would {1}', 'Replace': 'IF {0}, do this in its place: {1}', 'ToGraveyardOf': "goes to {0}'s graveyard",
    'CastFrom': 'cast {0} from {1}', 'ExileWith': 'exile {0} with {1} on it', 'Loses': 'loses {0}', 'LosesAll': 'loses all abilities', 'Prop3': '{0} and {1} and {2}', 'Other': 'other', 'OwnerOf': 'the owner of {0}', 'Under': "the battlefield, under {0}'s control", 'Entering': 'the battlefield, {0}', 'EnteringUnder': "the battlefield, {0}, under {1}'s control",
    'TappedIn': 'tapped', 'TransformedIn': 'transformed', 'TappedAttackingIn': 'tapped and attacking', 'AttachedIn': 'attached to {0}', 'Activate': 'can be activated only {0}', 'ActivateBoth': 'can be activated only {0} and only {1}', 'AsSorcery': 'when you could cast a sorcery', 'OnceEachTurn': 'once each turn', 'OnceOnly': 'once', 'InYourTurn': 'during your turn', 'InStep': 'during {0}', 'WhenTrue': 'if {0}',
    'ShuffleInto': 'shuffle {0} into {1}', 'PayBoth': 'pay {0} and {1} life', 'LookAtHand': "look at {0}'s hand", 'LookAt': 'look at {0}', 'CreateEqual': 'create {0}; how many = {1}', 'WasA': '{0} was a {1}', 'IsIn': '{0} is in {1}', 'TargetsThat': '{0} targets {1}', 'PlayerDoes': '{0} ⟦did it⟧', 'PlayerDoesnt': '{0} did NOT ⟦do it⟧',
    'UnderControl': "{0} under {1}'s control", 'BlocksThat': 'blocks {0}', 'BecomesTargetOf': 'becomes the target of a spell or ability controlled by {0}', 'BecomesBase': 'becomes a {0} with base power/toughness {1}', 'CantBlockThat': 'cannot block [{0}]', 'CantAttackPlayer': 'cannot attack {0}', 'ProtectionFromBoth': 'protection from {0} and from {1}', 'AllPlayers': 'all players', 'EnchantedPlayer': 'the player this is attached to',
    'MoreEnergy': 'one energy and {0}', 'NewTargets': 'choose new targets for {0}', 'CostsMore': 'costs {0} more to cast', 'CostsLessForEach': 'costs {0} less to cast, once for each [{1}]', 'GainLifeEqual': 'gain life; how much = {0}', 'LoseLifeEqual': 'lose life; how much = {0}',
    'DiscardHand': 'discard own whole hand', 'ControlsIt': '{0} controls {1}', 'PTEqual': 'power and toughness of {0} each = {1}', 'PowerEqual': 'power of {0} = {1}', 'PreventNext': 'prevent the next {0} damage dealt to {1} this turn', 'BlocksOnly': 'can block only [{0}]',
    'ClassLevel': 'pay {0} to reach level {1}', 'Otherwise': '⟦if that was not the case⟧: {0}', 'AsEntersMay': 'as this card enters, you may choose to: {0}', 'ThenS': '{0}; then {1}',
    'MayHaveDeal': 'you may choose: {0} deals {1} damage to {2}', 'EntersTappedAttacking': '{0} enters tapped and attacking', 'EntersPrepared': '{0} enters prepared', 'Explores': '{0} explores',
    'AdditionalLand': 'you may play one more land this turn', 'AdditionalLandEachTurn': 'you may play one more land in each of your turns', 'TapOrUntap': 'tap or untap {0}', 'CastOrCopy': 'cast or copy {0}',
    'ChooseFrom': 'choose {0} from ⟦the revealed hand⟧', 'ChooseSome': 'choose {0} of what is listed', 'DrawEqual': 'draw cards; how many = {0}', 'MillEqual': 'mill cards; how many = {0}',
    'CreateWithAbility': 'create {0} × {1}, having the ability [{2}]', 'CreateCopyAttacking': 'create {0} × token copy of {1}, tapped and attacking', 'AtEndOfCombat': 'at end of combat: {0}',
    'HasBoth': 'has {0} and the ability [{1}]', 'CantBeBlockedByMoreThan': 'cannot be blocked by more than {0} creature', 'StaysTappedNext': "does not untap in its controller's next untap step", 'AttacksUnblocked': 'attacks and is not blocked',
    'UnlocksDoor': 'you unlock this door', 
    'WasSpentOn': '{0} was spent to cast {1}', 'SearchedThisWay': '⟦you searched your library this way⟧', 'CitysBlessing': "you have the city's blessing",
    'TheSacrificed': '⟦the sacrificed {0}⟧', 'TheDiscarded': '⟦the discarded {0}⟧', 'TheRevealed': '⟦the revealed {0}⟧', 'OneOrTwoTargetsOf': 'one or two targets [{0}]', 
    'Named': '{0}, named {1}', 'OwnedBy': '{0}, owned by {1}', 'Targeting': '{0}, targeting {1}', 'Compared': '{0}, whose {1} is {2} {3}', 'PowerS': 'power', 'ToughnessS': 'toughness', 'ManaValueS': 'mana value', 'LessThan': 'less than', 'AtMostC': 'at most', 'EqualTo': 'equal to', 'GreaterThan': 'greater than', 'AtLeastC': 'at least',
    'Commander': 'commander', 'Historic': 'historic', 'FaceDown': 'face-down', 'ProtectionOfChoice': 'protection from a color you choose', 'AffinityFor': 'affinity for [{0}]', 'TokenNamed': '{0}, named {1}', 'OnTop': 'top of the library', 'BackInAnyOrder': 'top of the library, any order',
    'TheChosen': '⟦the chosen {0}⟧', 'TheExiled': '⟦the exiled {0}⟧', 'OfChosenType': '{0}, ⟦of the chosen type⟧', 'OfChosenColor': '{0}, ⟦of the chosen color⟧', 'OfTheChosenColor': '{0} ⟦of the chosen color⟧', 'ThisWay': '{0}, ⟦{1} this way⟧',
    'DestroyedP': 'destroyed', 'ExiledP': 'exiled', 'SacrificedP': 'sacrificed', 'DiscardedP': 'discarded', 'RevealedP': 'revealed', 'MilledP': 'milled', 'ReturnedP': 'returned', 'TappedP': 'tapped', 'ExiledWithSelf': '{0}, exiled by this card',
    'Continue': 'next: {0}', 'EnterAsCopy': 'you may choose: this card enters as a copy of any [{0}] on the battlefield', 'ForAsLongAs': '{1}, UNTIL THIS STOPS BEING TRUE: {0}', 'InsteadIf': 'IF {0}, replace the usual effect with: {1}', 
    'MayDuring': '{1} may choose to: {2} ({0})', 'ThisTurnSpan': 'this turn only', 'NextTurnSpan': 'until the end of your next turn', 'RatherThanCost': 'alternative to paying the mana cost: {0}', 'DealDivided': '{0} deals {1} damage split among {2}',
    'PreventTo': 'prevent all {0} dealt to {1} this turn', 'PreventBy': 'prevent all {0} dealt by {1} this turn', 'PreventToYou': 'prevent all {0} dealt to you this turn', 'AnyTargets': 'any number of targets', 'AmongObjects': '{0}',
    'PutWithRest': 'put {0} into: {1}; put the others into: {2}',
    'RevealUntil': 'reveal cards from own library until finding a [{0}]', 'ExileUntil': 'exile cards from own library until finding a [{0}]', 'DiscardAtRandom': 'discard {0}, at random', 'AttackWith': 'attack with {0}',
    'IsAlso': 'is additionally a {0}', 'BecomesAlso': 'becomes additionally a {0}', 'BecomesBlockedBy': 'becomes blocked by {0}', 'AnyNumber': 'any number of [{0}]',
    'AnyNumberTargets': 'any number of targets [{0}]', 'UpToOneOther': 'zero or one other target [{0}]', 'EachOfThese': 'each of: {0}', 'OneOrOne': 'one [{0}] or one [{1}], not targeted', 'InPlay': '{0}, on the battlefield', 'AttachedTo': '{0}, attached to {1}', 'SpendOnlyOn': 'this mana can be spent only to cast {0}',
    'DefendingPlayer': 'the defending player', 'EachOtherPlayer': 'each other player', 'The': 'the', 'ToGraveyardFromAnywhere': 'goes to a graveyard from anywhere', 'Battlefield': 'the battlefield', 
    'AGraveyard': 'any one graveyard', 'TopOf': "top of {0}'s library", 'BottomOf': "bottom of {0}'s library", 'BottomRandom': "bottom of {0}'s library, random order", 'BottomAnyOrder': "bottom of {0}'s library, any order",
    'AColor': 'a color', 'ACardType': 'a card type', 'ACreatureType': 'a creature type', 'AnOpponentChosen': 'an opponent', 'APlayerChosen': 'a player', 'ACardName': 'a card name', 'APlayer': 'a player', 'AndColor': '{0} and {1}', 'OrColor': '{0} or {1}',
    'CantBlock': 'cannot block', 'CantAttack': 'cannot attack', 'CantAttackOrBlock': 'cannot attack or block', 'CantBeBlocked': 'cannot be blocked', 'CantBeCountered': 'cannot be countered', 'CantBeBlockedBy': 'cannot be blocked by [{0}]',
    'BecomesTarget': 'becomes the target of a spell or ability', 'ExileFrom': 'exile {0} from {1}', 'PutOnto': 'move {0} from {1} to {2}', 'NonColor': 'non-{0}', 'NonType': 'non-{0}', 'NonSubtype': 'non-{0}', 'NonSuper': 'non-{0}',
    'EitherMana': '{0} or {1}', 'ThreeMana': '{0} or {1} or {2}', 'AnyOneColor': '{0} of any one color', 'Attach': 'attach {0} to {1}', 'DoesntUntap': 'does not untap in your untap step', 'StaysTapped': "does not untap in its controller's untap step",
    'ChooseOneOrBoth': 'choose one or both', 'ChooseOneOrMore': 'choose one or more', 'PayMana': 'pay {0}', 'Discard': 'discard {0}', 'Sacrifice': 'sacrifice {0}', 'Cast': 'cast {0}', 'Exile': 'exile {0}', 'Destroy': 'destroy {0}', 'Tap': 'tap {0}', 'Untap': 'untap {0}',
    'Choose': 'choose {0}', 'ChooseTarget': 'choose {0}', 'Reveal': 'reveal {0}', 'Transform': 'transform {0}', 'Becomes': 'becomes {0} {1}', 'BecomesWith': 'becomes {0} {1}, having {2}', 'Enters': 'enters the battlefield',
    'Kicked': '{0} was kicked', 'ExileUntilLeaves': 'exile {0} until this card leaves the battlefield', 'LoyaltyUp': 'add {0} loyalty', 'LoyaltyDown': 'remove {0} loyalty',
}
SHAPE = {'Triggered': [('When', 0), ('Then', 1)], 'TriggeredIf': [('When', 0), ('Only if', 1), ('Then', 2)], 'Activated': [('Pay', 0), ('Then', 1)],
         'ModalTriggered': [('When', 0), ('Then', 1)], 'ModalActivated': [('Pay', 0), ('Then', 1)], 'AdditionalCost': [('Extra cost to cast', 0)], 'AsEnters': [('As it enters, choose', 0)]}


def tree(s):
    toks, i = re.findall(r'"[^"]*"|[()]|[^\s()]+', s), 0

    def atom():
        nonlocal i
        t = toks[i]; i += 1
        if t != '(':
            return [t]
        out = app(); i += 1
        return out

    def app():
        nonlocal i
        head = [toks[i]]; i += 1
        while i < len(toks) and toks[i] != ')':
            head.append(atom())
        return head
    return app()


def say(t):
    f, xs = t[0], [say(x) for x in t[1:]]
    if f in SKIP and xs:
        return xs[0]
    if f in SAY:
        return SAY[f].format(*xs).replace("you's", 'your')
    if m := re.match(r'(?:type|sub|super|counter|kw[cn]*|actn?|mana)_(.*)', f):
        w = m[1].replace('_', '/' if f.startswith('mana') else ' ')
        w = '{' + w + '}' if f.startswith('mana') else w.lower() if f.startswith(('type', 'super')) else w
        return ' '.join([w, *xs])
    return ' '.join([re.sub(r'(?<=[a-z0-9])(?=[A-Z])', ' ', f).lower(), *(f'({x})' if ' ' in x else x for x in xs)]) if not re.match(r'[-\d"]', f) else f


def pretty(t):
    """Tokens back to something close to printed text."""
    t = re.sub(r'# (\d+)', lambda m: ['zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten'][int(m[1])] if int(m[1]) < 11 else m[1], t)
    t = re.sub(r'\{ (\d+) \}', r'{\1}', t)
    t = re.sub(r'([+-]) (\d+|x)', r'\1\2', t)
    t = re.sub(r'(\S+) / (\S+)', r'\1/\2', t)
    t = re.sub(r" (['’]s\b|[.,:;])", r'\1', t).replace('“ ', '“').replace(' ”', '”').replace('} {', '}{').replace('~', 'CARDNAME')
    return t[:1].upper() + t[1:]


def main():
    seed = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    lex = json.load(open(LIST))
    slots = Slots(Words(lex), lex)
    abil = collections.defaultdict(list)
    for l in open(os.path.join(BUILD, 'abilities_work.tsv')):
        a, _, t, text = l.rstrip('\n').split('\t')
        abil[a].append((t, text))
    binds = collections.defaultdict(list)
    for l in open(os.path.join(BUILD, 'bindings_work.tsv')):
        o, place, ref, cands, text, a = l.rstrip('\n').split('\t')
        binds[a, text].append((o, ref, cands.split(' | ')))
    names = {c['oracle_id']: c['name'] for c in map(json.loads, open(os.path.join(BUILD, 'work.jsonl')))}
    rng = random.Random(seed)
    pool = {False: {}, True: {}}
    for a in rng.sample(sorted(abil), len(abil)):
        for i, (t, text) in enumerate(abil[a]):
            if t != '-' and not t.startswith('KeywordUnit') and len(text.split()) > 6:
                pool[bool(binds.get((a, text)))].setdefault(slots.pattern(text), (a, i))
    picks = rng.sample(sorted(pool[False].values()), N // 2) + rng.sample(sorted(pool[True].values()), N // 2)
    rng.shuffle(picks)
    items = []
    for a, i in picks:
        t, text = abil[a][i]
        root = tree(t)
        node = root[1] if root[0] == 'Say' else root
        rows = [(k, say(node[j + 1])) for k, j in SHAPE[node[0]]] if node[0] in SHAPE else [('Meaning', say(node))]
        refs = []
        for o, ref, cands in binds.get((a, text), []):
            got = say(tree(cands[0])) if o in ('Bound', 'ByRule') else {'Ambiguous': 'not decided: several fit', 'Unbound': 'not decided: nothing fits', 'Blocked': 'not decided: an earlier sentence is not understood'}[o]
            refs.append((say(tree(ref)), got))
        items.append(dict(card=names[a.split('/')[0]], before=[pretty(x) for _, x in abil[a][:i]], text=pretty(text), rows=rows, refs=list(dict.fromkeys(refs))))
    e = html.escape
    body = ''.join(
        f'<li><p class="card">{e(x["card"])}</p>' + (f'<p class="before">{e(" ".join(x["before"]))}</p>' if x['before'] else '') + f'<p class="text">{e(x["text"])}</p><dl>'
        + ''.join(f'<dt>{e(k)}</dt><dd>{e(v)}</dd>' for k, v in x['rows']) + ''.join(f'<dt class="ref">{e(r)}</dt><dd>means: {e(g)}</dd>' for r, g in x['refs'])
        + f'</dl><div class="mark" data-n="{n}"><button data-v="right">Right</button><button data-v="wrong">Wrong</button><button data-v="unsure">Not sure</button><input aria-label="Note" placeholder="What is wrong?"></div></li>'
        for n, x in enumerate(items, 1))
    page = open(os.path.join(os.path.dirname(__file__), 'review_template.html')).read().replace('%%ITEMS%%', body).replace('%%SEED%%', str(seed)).replace('%%N%%', str(len(items)))
    open(os.path.join(BUILD, 'review.html'), 'w').write(page)
    for n, x in enumerate(items, 1):
        print(f'{n}. {x["card"]}: {" ".join(x["before"])} >>> {x["text"]}')
        for k, v in x['rows']: print(f'     {k}: {v}')
        for r, g in x['refs']: print(f'     {r} = {g}')


if __name__ == '__main__':
    main()
