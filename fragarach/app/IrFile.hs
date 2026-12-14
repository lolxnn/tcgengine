-- | The typed IR as files. Cards come from standard input as the units that `harness` prepares; files as `Sexp.hs` writes them.
--   ir write < CARDS > FILE   every card whose whole text has a program without holes; the number of the others is said
--   ir read < CARDS           every card, whole: an ability that a stage refused is `(unread STAGE (REASONS) TEXT)`;
--                             on stderr, cards and abilities counted by stage
--   ir check < FILE           reads, checks the types, and says what is wrong and where
--   ir engine HEADERS < FILE   each card in the engine's card language, as `convert` writes it (HEADERS: what is printed besides the text)
--   ir test < CARDS           the law: written and read again, each ability is the same IR. Numbers only
module IrFile (main) where

import Data.Either (lefts)
import Data.Function (on)
import Data.List (groupBy, isPrefixOf, nub)
import System.Environment (getArgs)
import System.Exit (exitFailure)
import System.IO (hPutStrLn, stderr)
import qualified Data.Map.Strict as M
import Core (naming)
import qualified Core as C
import Engine
import Face
import Sexp
import IrCheck (check)
import Typed

main :: IO ()
main = do
  as <- getArgs
  s <- getContents
  case as of
    ["write"] -> do
      let (done, rest) = split s
      mapM_ (\(t, o, fs) -> putStrLn (writeCard t o fs)) done
      hPutStrLn stderr (show (length done) ++ " cards written, " ++ show rest ++ " not: no complete program")
    ["read"] -> readAll (map row (lines s))
    ["check"] -> do
      let rs = map (>>= check) (readCards s)
          wrong = lefts rs
      mapM_ putStrLn wrong
      putStrLn (show (length rs - length wrong) ++ " cards fit, " ++ show (length wrong) ++ " do not")
      if null wrong then return () else exitFailure
    "test" : _ -> do
      let (done, rest) = split s
          results = [law fs (readCards (writeCard t o fs)) (t, o) | (t, o, fs) <- done]
          count w = length (filter (== w) results)
      if as == ["test", "show"] then mapM_ (\(x, (_, _, fs)) -> if x == "another IR" then mapM_ putStrLn (concatMap (C.face . snd) fs) else return ()) (zip results done) else return ()
      mapM_ (\(k, n) -> putStrLn (k ++ "\t" ++ show n)) ([("cards without a full IR", rest), ("cards written", length done)] ++ [(w, count w) | w <- ["the same IR", "another IR", "another name or number", "not read", "the types do not fit"]])
    ["engine", f] -> do
      hs <- headers <$> readFile f
      mapM_ (either (hPutStrLn stderr) (toEngine hs)) (map (>>= check) (readCards s))
    _ -> error "ir write|check|engine|test"

-- | The same lines as `Convert.hs`: the card's number and "ok" or the reason of the refusal, then the card.
toEngine :: M.Map String (String, [Header]) -> Entry -> IO ()
toEngine hs e = case M.lookup (oracle_ e) hs of
  Nothing -> say "no header"
  Just (lay, fs) -> case convert (oracle_ e) lay [(h, concat [as | (k, as) <- faces_ e, k == n]) | (n, h) <- zip [1 ..] fs] of
    Right x -> say "ok" >> putStrLn (render x)
    Left m -> say m
  where say m = putStrLn (">> " ++ oracle_ e ++ "\t" ++ m)

-- | The cards with a full IR, in canonical form, and the number of the others.
split :: String -> ([(String, String, [(Int, [C.Ability])])], Int)
split s = ([x | Right x <- xs], length [() | Left () <- xs])
  where
    xs = map one (cards (map row (lines s)))
    one (rs, fs) | all (null . snd) fs, Just as <- mapM (mapM full . fst) fs = Right (title (head rs), card (head rs), zip (map ((+ 1) . read) (nub (map side rs))) as)
                 | otherwise = Left ()
    full a = case typed a of { Right (x, e) | null (holes e) -> Just (plain x); _ -> Nothing }

-- | One card, whole: every ability is its IR, or `unread` with the first stage that refused it (parse, reference,
-- compile, type), every reason that stage gave, and its text. So every card has an IR (plan, phase 5).
readOne :: Int -> [Row] -> [C.Ability]
readOne n f = map (either id snd) (scoped "type" (zipWith typeOne xs (scoped "compile" (map compileOne xs))))
  where
    xs = faceAbilities n (groupBy ((==) `on` number) f)
    -- the stages in order, each ability alone: unread (Left), or its compiled program and, once typed, its IR (Right)
    compileOne (a, missing, r)
      | not (null missing) = Left (unreadAt r (stage missing) (reasons missing r))
      | C.impossible [a] = Left (unreadAt r "compile" ["acts on itself"])
      | otherwise = Right (a, a)
    typeOne (_, _, r) y = case y of
      Left u -> Left u
      Right (a, _) -> case typed a of
          Left m -> Left (unreadAt r "type" [m])
          Right (x, e) | not (null (holes e)) -> Left (unreadAt r "type" ["hole: " ++ h | h <- reverse (holes e)])
                       | again (plain x) -> Right (a, plain x)
                       | otherwise -> Left (unreadAt r "type" ["no way back from the IR"])
    -- then the names, after compiling and again after typing, on the program kept so far: an ability that uses a name
    -- defined nowhere among the abilities kept is unread too, which can take the definition of a name from another, so
    -- until nothing changes. After typing, this also finds a name the IR does not keep. MEASURED (work, 2026-12-14): "had
    -- a -1/-1 counter on it … draw that many": the IR's condition drops the name its body uses, written `(amount ?)`
    scoped st ys = case [k | (k, out) <- zip [0 :: Int ..] (outs ys), not (null out)] of
      [] -> ys
      bad -> scoped st [if k `elem` bad then Left (unreadAt r st ["name out of scope"]) else y | (k, (y, (_, _, r))) <- zip [0 ..] (zip ys xs)]
    outs ys = let kept = [(k, p) | (k, Right (_, p)) <- zip [0 :: Int ..] ys]
                  o = M.fromList (zip (map fst kept) (C.outOfScopeEach (map snd kept)))
              in [M.findWithDefault [] k o | k <- [0 .. length ys - 1]]
    -- what goes back to the core must type to itself again, and have no part without a way back (`Typed.plain` writes `?`)
    again p = null (C.overAbility (\s -> [[] | any unknown (C.stmtTerms s)]) (\t -> [[] | unknown t]) p)
              && case typed p of { Right (y, e) -> null (holes e) && plain y == p; Left _ -> False }
    unknown t = C.App "?" [] `elem` C.subterms t
    unreadAt r s ws = C.Ability_ (C.Unread s (nub ws) (unwords (map text_ r))) [] [] [] [] Nothing
    stage ms | any (`elem` ["not parsed", "frame"]) ms = "parse"
             | any (isPrefixOf "reference ") ms = "reference"
             | otherwise = "compile"
    reasons ms r = ["not parsed: " ++ text_ x | x <- r, source x == "-", sort_ x /= "frame"] ++ filter (/= "not parsed") ms

-- | Each card of the units, whole, as an IR file; on stderr, cards and abilities counted by what became of them.
readAll :: [Row] -> IO ()
readAll rows = do
  let cs = [(head c, zip (map ((+ 1) . read) (nub (map side c))) (faces c)) | c <- groupBy ((==) `on` card) rows]
      faces c = [readOne n f | (n, f) <- zip [0 ..] (groupBy ((==) `on` side) c)]
      stageOf a = case C.form a of { C.Unread s _ _ -> Just s; _ -> Nothing }
      as = [a | (_, fs) <- cs, (_, xs) <- fs, a <- xs]
      unread = [s | a <- as, Just s <- [stageOf a]]
      whole = length [() | (_, fs) <- cs, all (all ((== Nothing) . stageOf) . snd) fs]
  mapM_ (\(r, fs) -> putStrLn (writeCard (title r) (card r) fs)) cs
  mapM_ (\(k, v) -> hPutStrLn stderr (k ++ "\t" ++ show v))
    ([("cards", length cs), ("cards with a full IR", whole), ("cards with an unread ability", length cs - whole), ("abilities", length as), ("abilities unread", length unread)]
     ++ [("abilities unread at " ++ s, length (filter (== s) unread)) | s <- ["parse", "reference", "compile", "type"]])

law :: [(Int, [C.Ability])] -> [Either String Entry] -> (String, String) -> String
law fs rs (t, o) = case rs of
  [Right e] | (title_ e, oracle_ e) /= (t, o) -> "another name or number"
            | otherwise -> case mapM (mapM (mapM (either (const Nothing) (Just . plain . fst) . typed))) (faces_ e) of
                Nothing -> "the types do not fit"
                Just gs | map (fmap (map (C.ability (names gs)))) gs == map (fmap (map (C.ability (names fs)))) fs -> "the same IR"
                        | otherwise -> "another IR"
  _ -> "not read"
  where names = naming . concatMap snd
