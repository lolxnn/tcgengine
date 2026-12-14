-- | The circle: English, typed IR, English, typed IR. `say PGF CARDS EVERY OUT SAID [numbers]` takes one ability in EVERY:
-- compiles it, types it, and from the typed IR alone says it in English. A proposal counts if it compiles to the same IR.
-- OUT gets what happened, to be read (not with "numbers": the way to run it on dev). SAID gets the sentences as units
-- without trees, for `circle.py`, which parses them anew; `say again CARDS` then compiles those and compares.
-- `say cards PGF CARDS K N` prints all there is to know of each card (the K-th of every N), for the tracker.
module Main (main) where

import Data.Function (on)
import Data.List (groupBy, intercalate, sortOn)
import qualified Data.Map.Strict as M
import System.Environment (getArgs)
import qualified PGF
import Back
import Core
import qualified Core as C
import Face
import Sexp (write, readCards, Entry (..))
import Typed
import Mutate (cellsOf, stable)
import Par (forceAll)
import GHC.Clock (getMonotonicTime)
import Control.Exception (evaluate)
import System.IO (hPutStrLn, stderr)

main :: IO ()
main = do
  as <- getArgs
  case as of
    ["again", f] -> compareAgain f
    ["cards", p, f, k, n] -> everyCard p f (read k) (read n)
    ["why", p, f, k, n] -> whyNot p f (read k) (read n)
    ["gen", p, f, every, k, out, said] -> generated p f (read every) (read k) out said
    "ir" : p : types_ -> fromIr p (take 1 types_)
    p : f : every : out : said : more -> speak p f (read every) out said (more == ["numbers"])
    _ -> error "say PGF CARDS EVERY OUT SAID [numbers] | say again SAID"

-- | `say ir PGF [TYPES] < FILE`: each card of an IR file (docs/ir-format.md) in the grammar's words, an ability a line, as
-- the measured cards are said: the first proposal that compiles to the same IR. An ability with no such sentence is a `;`
-- line that says so. The words are the grammar's normalized tokens ("# 1", "{ 2 }", "~" for the card's name), not printed
-- typography. TYPES (oracle id, face from 1, type line; tab-separated) gives the type lines: only "Equipment" changes what is
-- said ("equipped creature"); without it no card is one.
fromIr :: FilePath -> [FilePath] -> IO ()
fromIr p tf = do
  pgf <- PGF.readPGF p
  s <- getContents
  ts <- case tf of
    [f] -> M.fromList . map ((\cs -> case cs of { o : k : t : _ -> ((o, k), t); _ -> (("", ""), "") }) . splitOn '\t') . lines <$> readFile f
    _ -> return M.empty
  let g = grammar pgf
      lang = head (PGF.languages pgf)
      fit c = case typed c of { Right (x, e) | null (holes e) -> let d = plain x in Just (d, printed d); _ -> Nothing }
      entries = readCards s
      one e k a = case fit a of
        _ | C.Unread st ws t <- C.form a -> "; unread at " ++ st ++ " (" ++ intercalate "; " ws ++ "): " ++ t
        Nothing -> "; the types do not fit"
        Just (d, ir) -> let r0 = Row { card = oracle_ e, title = title_ e, side = show (k - 1), types = M.findWithDefault "" (oracle_ e, show k) ts, number = "0", sort_ = "sentence", label_ = "", source = "-", text_ = "" }
                        in case sayBack pgf lang g [[r0]] d ir of
                             Right es -> unwords (map (textOf pgf lang) (concat es))
                             Left w -> "; " ++ w
      said = [[[(k, one e k a) | a <- as] | (k, as) <- faces_ e] | Right e <- entries]
  forceAll (sum . map (sum . map (length . snd))) said
  mapM_ putStrLn (concat (zipWith card_ [e | Right e <- entries] said) ++ ["; " ++ m | Left m <- entries])
  where
    card_ e fs = ("(card " ++ show (title_ e) ++ " (oracle-id " ++ show (oracle_ e) ++ "))") : concat [["; face " ++ show k | length fs > 1] ++ map snd l | l@((k, _) : _) <- fs]
    splitOn c xs = case break (== c) xs of { (a, _ : b) -> a : splitOn c b; (a, []) -> [a] }

-- | The IR of one ability, printed: names by order, nothing else left out.
irOf :: [[Row]] -> Maybe (Ability, String)
irOf ls = case compileFace 0 ls of
  ([a], []) | Right (x, e) <- typed a, null (holes e) -> let c = plain x in Just (c, printed c)
  _ -> Nothing

-- | An ability's IR as one string, names by order: what two abilities are compared by. Both ways in (rows and IR files) must
-- use this one function: they once joined the lines differently, and no ability of more than one line could match.
printed :: Ability -> String
printed c = intercalate "\\n" (ability (naming [c]) c)

-- | The rows of a cards file, read whole now: lazy reading would leave the file to be read by whichever thread first
-- needs a row (Par.forceAll), each read taking the handle's lock.
readRows :: FilePath -> IO [Row]
readRows f = do
  s <- readFile f
  _ <- evaluate (length s)
  return (map row (lines s))

-- | The lines that can be read alone: an ability, or a modal head with its modes.
groups :: [Row] -> [[[Row]]]
groups rows = [g | face <- groupBy ((==) `on` (\r -> (card r, side r))) rows, g <- join (groupBy ((==) `on` number) face)]
  where
    join ls = case ls of
      l : rest | (ms, rest') <- span (any ((== "mode") . sort_)) rest, not (null ms) -> (l : ms) : join rest'
               | otherwise -> [l] : join rest
      [] -> []

speak :: FilePath -> FilePath -> Int -> FilePath -> FilePath -> Bool -> IO ()
speak p f every out saidTo quiet = do
  pgf <- PGF.readPGF p
  rows <- readRows f
  let g = grammar pgf
      lang = head (PGF.languages pgf)
      sample = [ls | (n, ls) <- zip [0 :: Int ..] (groups rows), n `mod` every == 0]
      irs = map irOf sample   -- one per ability, so the list is known before any is compiled (Par.forceAll)
      known = [(ls, c, s) | (ls, Just (c, s)) <- zip sample irs]
      hits = [sayBack pgf lang g ls c s | (ls, c, s) <- known]
      -- what was said, as text and as units: GF linearizes each found sentence once, on every core
      texts = [either (const "") said h | h <- hits]
      units = [case h of { Right es -> concat (units_ pgf lang ls c es); Left _ -> [] } | ((ls, c, _), h) <- zip known hits]
      done = zipWith3 (\(ls, c, s) hit t -> (ls, c, s, fmap (const t) hit)) known hits texts   -- with the text said
      said es = unwords (map (textOf pgf lang) (concat es))
      was ls = unwords (words (unwords (map text_ (concat ls))))
      kindOf a = case (modes a, form a) of { (Just _, _) -> "modal"; (_, Keyword _) -> "keyword"; (_, Triggered _) -> "triggered"; (_, Activated _) -> "activated"; (_, Static) -> "static"; (_, Spell) -> "spell"; _ -> "other" }
      verdict (ls, _, _, h) = case h of { Left w -> w; Right t | t == was ls -> "same words"; _ -> "same meaning, other words" }
      table xs = M.toList (M.fromListWith (+) [(x, 1 :: Int) | x <- xs])
  t0 <- getMonotonicTime
  forceAll (maybe 0 (length . snd)) irs   -- each ability's IR, then the search for its sentence: on every core
  t1 <- getMonotonicTime
  forceAll (either length length) hits
  forceAll length texts
  forceAll (sum . map (length . text_)) units
  t2 <- getMonotonicTime
  hPutStrLn stderr ("seconds: abilities " ++ show (t1 - t0) ++ ", sentences " ++ show (t2 - t1))
  putStrLn ("abilities sampled\t" ++ show (length sample))
  putStrLn ("with a full IR\t" ++ show (length done))
  mapM_ (\(k, n) -> putStrLn ("all: " ++ k ++ "\t" ++ show n)) (table (map verdict done))
  mapM_ (\((k, v), n) -> putStrLn (k ++ ": " ++ v ++ "\t" ++ show n)) (table [(kindOf c, verdict d) | d@(_, c, _, _) <- done])
  writeFile saidTo (unlines [ intercalate "\t" [show n, s, card r, title r, side r, types r, number r, sort_ r, label_ r, "-", text_ r]
                            | (n, ((_, _, s, Right _), us)) <- zip [0 :: Int ..] (zip done units), r <- us])
  if quiet then return () else
    writeFile out (unlines [ intercalate "\n" (("## " ++ verdict d) : ["  was | " ++ text_ r | r <- concat ls] ++ ["  now | " ++ t | Right t <- [h]] ++ map ("      " ++) (ability (naming [c]) c)) ++ "\n" | d@(ls, c, _, h) <- sortOn verdict done])

-- | The first proposal that has words and compiles to the same IR. Where the grammar has no words for a tree, GF gives none
-- and reports nothing, and the tree would still compile: that is no sentence.
sayBack :: PGF.PGF -> PGF.Language -> Grammar -> [[Row]] -> Ability -> String -> Either String [[E]]
sayBack pgf lang g ls c s = case [es | es <- tries, let rs = units_ pgf lang ls c es, all (all (not . null . text_)) rs, Just (_, s') <- [irOf rs], s' == s] of
  es : _ -> Right es
  [] -> Left (if null tries then "no sentence found" else "only other meanings found")
  where tries = backAll 400 g (types (head (concat ls))) c

-- | The property test of the algebra (docs/design/plan.md, phase 1): programs made by putting a subterm of one work ability in
-- a slot of another (`Mutate.hs`), one cell in EVERY, up to K well-typed programs per cell. Each must be said and compile back
-- to itself. Prints numbers; OUT gets one line per cell, SAID the sentences for `circle.py` and `say again`.
generated :: FilePath -> FilePath -> Int -> Int -> FilePath -> FilePath -> IO ()
generated p f every k out saidTo = do
  pgf <- PGF.readPGF p
  rows <- readRows f
  let g = grammar pgf
      lang = head (PGF.languages pgf)
      gs = groups rows
      irs = map irOf gs   -- one per group, so the list is known before any is compiled (Par.forceAll)
      bases = [(ls, c) | (ls, Just (c, _)) <- zip gs irs]
      lss = map fst bases
      cells = [x | x@((pl, hd), _, _, _) <- cellsOf (map snd bases), stable (pl ++ " " ++ hd) `mod` every == 0]   -- by a hash of the cell, so that the sample does not move when the corpus does
      fit c = case typed c of { Right (x, e) | null (holes e) -> let d = plain x in Just (d, intercalate "\\n" (ability (naming [d]) d)); _ -> Nothing }
      tried = [ (cell, known, [(ls, d, s, sayBack pgf lang g ls d s) | (ls, d, s) <- take k (nubOn (\(_, _, s) -> s) [(lss !! i, d, s) | (i, c) <- cs, Just (d, s) <- [fit c]])])
              | (cell, known, _, cs) <- cells ]
      sortsOf = M.fromList [(cell, so) | (cell, _, so, _) <- cells]
      nubOn h = go []
        where go seen xs = case xs of { [] -> []; x : r | h x `elem` seen -> go seen r | otherwise -> x : go (h x : seen) r }
      ok h = case h of { Right _ -> True; _ -> False }
      said es = unwords (map (textOf pgf lang) (concat es))
      line (cell, known, ps) = intercalate "\t" ([sortsOf M.! cell, fst cell, snd cell, if known then "filled" else "new", show (length ps), show (length (filter (\(_, _, _, h) -> ok h) ps))]
        ++ take 1 [either id said h ++ "\t" ++ concatMap (\c -> if c == '\n' then " | " else [c]) s | (_, _, s, h) <- ps, not (ok h)])
      count p_ = length (filter p_ tried)
      typedCells known = [t | t@(_, kn, ps) <- tried, kn == known, not (null ps)]
      allSaid (_, _, ps) = all (\(_, _, _, h) -> ok h) ps
      put_ k_ v = putStrLn (k_ ++ "\t" ++ show (v :: Int))
  t0 <- getMonotonicTime
  forceAll (maybe 0 (length . show . fst)) irs   -- every ability's IR: independent, so on every core
  tb <- getMonotonicTime
  _ <- evaluate (length cells)
  t1 <- getMonotonicTime
  forceAll (\(_, _, ps) -> length ps) tried
  t2 <- getMonotonicTime
  -- the search for each program's sentence is the cost: done on every core, then read in order below
  forceAll (\(_, _, ps) -> sum [either length (const 1) h | (_, _, _, h) <- ps]) tried
  t3 <- getMonotonicTime
  hPutStrLn stderr ("seconds: abilities " ++ show (tb - t0) ++ ", cells " ++ show (t1 - tb) ++ ", programs " ++ show (t2 - t1) ++ ", said " ++ show (t3 - t2))
  put_ "cells sampled" (length tried)
  mapM_ (\(name_, kn) -> do
          put_ (name_ ++ ": cells") (count (\(_, x, _) -> x == kn))
          put_ (name_ ++ ": cells with a well-typed program") (length (typedCells kn))
          put_ (name_ ++ ": cells whose every program is said") (length (filter allSaid (typedCells kn)))
          put_ (name_ ++ ": programs") (sum [length ps | (_, _, ps) <- typedCells kn])
          put_ (name_ ++ ": programs said") (sum [length [() | (_, _, _, h) <- ps, ok h] | (_, _, ps) <- typedCells kn]))
        [("filled in the corpus", True), ("new", False)]
  let bySort = M.fromListWith (\(a, b) (c, d) -> (a + c, b + d)) [(sortsOf M.! cell, (1 :: Int, fromEnum (allSaid t))) | t@(cell, False, ps) <- tried, not (null ps)]
  mapM_ (\(so, (n, m)) -> putStrLn ("new, by sort: " ++ so ++ "\t" ++ show m ++ " of " ++ show n)) (sortOn (negate . fst . snd) (M.toList bySort))
  writeFile out (unlines (map line tried))
  writeFile saidTo (unlines [ intercalate "\t" [show n, s, card r, title r, side r, types r, number r, sort_ r, label_ r, "-", text_ r]
                            | (n, (ls, d, s, Right es)) <- zip [0 :: Int ..] [x | (_, _, ps) <- tried, x <- ps], r <- concat (units_ pgf lang ls d es)])

-- | One line per fact, with the card's number first: "gap" for what its faces lack, "ability" with its holes, the IR as it is
-- read and as an S-expression, "refused" by types, "back" for what came of saying each line again.
everyCard :: FilePath -> FilePath -> Int -> Int -> IO ()
everyCard p f k n = do
  pgf <- PGF.readPGF p
  rows <- readRows f
  let g = grammar pgf
      lang = head (PGF.languages pgf)
      line xs = putStrLn (intercalate "\t" (map (concatMap (\c -> case c of { '\n' -> "\\n"; '\t' -> " "; _ -> [c] })) xs))
      whole (rs, fs) = do
        let name_ = card (head rs)
            names = naming (concatMap fst fs)
        sequence_ [line [name_, "gap", show i, x] | (i, (_, gaps_)) <- zip [0 :: Int ..] fs, x <- gaps_]
        sequence_ [case typed a of
            Left e -> line [name_, "refused", show i, e, unlines (ability names a)]
            Right (x, e) -> line [name_, "ability", show i, intercalate "|" (holes e), intercalate "\n" (ability names (plain x)), write names (plain x)]
          | (i, (as, _)) <- zip [0 :: Int ..] fs, a <- as]
        sequence_ [line [name_, "back", either id (const "said") h, unwords (map text_ (concat ls)), either (const "") (unwords . map (textOf pgf lang) . concat) h]
          | ls <- groups rs, Just (c, s) <- [irOf ls], let h = sayBack pgf lang g ls c s]
  mapM_ whole [c | (i, c) <- zip [0 ..] (cards rows), i `mod` n == k]

-- | For abilities that come back only with other meanings: the text, its program, and the nearest of the first proposals
-- (the one that shares the most lines) with the program that makes.
whyNot :: FilePath -> FilePath -> Int -> Int -> IO ()
whyNot p f k n = do
  pgf <- PGF.readPGF p
  rows <- readRows f
  let g = grammar pgf
      lang = head (PGF.languages pgf)
      prog c = ability (naming [c]) c
      look (ls, c, s) = case sayBack pgf lang g ls c s of
        Left ('o' : _) -> putStrLn (unlines (("## " ++ unwords (map text_ (concat ls))) : map ("  was " ++) (prog c) ++ case near of
          (es, d) : _ -> ("  -- " ++ unwords (map (textOf pgf lang) (concat es))) : map ("  now " ++) [l | l <- prog d, l `notElem` prog c]
          [] -> ["  -- no proposal compiles: " ++ unwords (map (textOf pgf lang) (concat (concat (take 1 tries))))]))
        _ -> return ()
        where tries = backAll 400 g (types (head (concat ls))) c
              near = sortOn (\(_, d) -> length (filter (`notElem` prog c) (prog d)) + length (filter (`notElem` prog d) (prog c))) [(es, d) | es <- tries, let rs = units_ pgf lang ls c es, all (all (not . null . text_)) rs, Just (d, _) <- [irOf rs]]
  mapM_ look [(ls, c, s) | (i, ls) <- zip [0 ..] (groups rows), i `mod` n == k, Just (c, s) <- [irOf ls]]

textOf :: PGF.PGF -> PGF.Language -> E -> String
textOf pgf lang e = maybe "?" (unwords . words . PGF.linearize pgf lang) (PGF.readExpr (showE e))

-- | What was said, as the units of a card: only the card's name and types are kept from the original.
units_ :: PGF.PGF -> PGF.Language -> [[Row]] -> Ability -> [[E]] -> [[Row]]
units_ pgf lang ls c es =
  [ [ r0 {number = show n, sort_ = kind n s, source = s, label_ = label n k, text_ = textOf pgf lang e} | (k, e) <- zip [0 :: Int ..] l, let s = showE e] | (n, l) <- zip [0 :: Int ..] es ]
  where
    r0 = head (concat ls)
    kind n s | n > 0 = "mode"
             | take 11 s == "KeywordUnit" = "keyword"
             | Chapter _ <- form c = "chapter"
             | otherwise = "sentence"
    label n k = case (n, k, form c, [w | App "rule" [App w []] <- limits c]) of
      (0, _, Chapter x, _) -> x
      (0, 0, _, w : _) -> w
      _ -> ""

-- | Units parsed anew: do they compile to the IR they were said from?
compareAgain :: FilePath -> IO ()
compareAgain f = do
  ls <- map cols . lines <$> readFile f
  let gs = [(s, map (row . intercalate "\t" . drop 2) g) | g@((_ : s : _) : _) <- groupBy ((==) `on` take 1) ls]
      check (s, rows) | any ((== "-") . source) rows = "the sentence does not parse"
                      | otherwise = case irOf (groupBy ((==) `on` number) rows) of
                          Just (_, s') | s' == s -> "same IR"
                          Just _ -> "another IR"
                          Nothing -> "no full IR"
      res = map check gs
  mapM_ (\(k, n) -> putStrLn ("parsed anew: " ++ k ++ "\t" ++ show n)) (M.toList (M.fromListWith (+) [(x, 1 :: Int) | x <- res]))
  writeFile (f ++ ".differs") (unlines [r ++ "\t" ++ intercalate " / " (map text_ rows) ++ "\t" ++ s ++ "\t" ++ maybe "" snd (irOf (groupBy ((==) `on` number) rows)) | (r, (s, rows)) <- zip res gs, r /= "same IR"])
  where cols l = case break (== '\t') l of { (a, _ : b) -> a : cols b; (a, []) -> [a] }
