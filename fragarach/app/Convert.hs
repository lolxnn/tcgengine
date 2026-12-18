-- | Writes compiled cards in the engine's card language. Reads build/cards_*.tsv on stdin; the argument is a file with
-- what is printed on each face of each card besides its text. For each card: a line with its id and "ok" or the reason
-- of the refusal, then the card. It converts the canonical form, as `ir engine` does from a file.
-- With `--tags` (a draft, arch: fragarach.tiers), each card is followed by a line `;@ PATH ABILITIES` for each form
-- written from an ability: PATH the indices from the card's list down to the form (`3`, `6.2` in a back face),
-- ABILITIES the face and number of the Oracle abilities it was written from (`0/1`, `0/0,0/2`).
module Convert (main) where

import Control.Monad (when)
import Data.Function (on)
import Data.List (groupBy, intercalate, nub)
import qualified Data.Map.Strict as M
import System.Environment (getArgs)
import Core (Ability)
import Engine
import Face
import Sexp (apart)
import Typed (Env (holes), plain, typed)
import Wording (norm)

main :: IO ()
main = do
  args <- getArgs
  let (tagged, f) = case args of
        ["--tags", x] -> (True, x)
        [x] -> (False, x)
        _ -> error "convert [--tags] HEADERS < CARDS"
  hs_ <- headers <$> readFile f
  rows <- map row . lines <$> getContents
  mapM_ (one tagged hs_) (cards rows)
  where
    one tagged hs_ (rs, fs) = case M.lookup oid hs_ of
      _ | any (not . null . snd) fs -> say "not compiled"
      Nothing -> say "no header"
      Just (lay, hs) -> case convertTagged oid lay [(h, zip (M.findWithDefault [] (show n) texts) (M.findWithDefault [] (show n) ids)) | (n, h) <- zip [0 :: Int ..] hs] of
        Right (x, ts) -> do
          say "ok"
          putStrLn (render x)
          when tagged (mapM_ (\(p, t) -> putStrLn (";@ " ++ intercalate "." (map show p) ++ " " ++ t)) ts)
        Left m -> say m
      where
        oid = card (head rs)
        say m = putStrLn (">> " ++ oid ++ "\t" ++ m)
        -- a face without text has no rows
        sides = nub (map side rs)
        texts = M.fromList (zip sides (apart (map (map canonical . fst) fs)))
        -- each ability's Oracle lines, as `cards` groups the face (the same abilities, in the same order)
        ids = M.fromList (zip sides [ [intercalate "," (nub [side r ++ "/" ++ number r | r <- lines_]) | (_, _, lines_) <- faceAbilities n (groupBy ((==) `on` number) face)]
                                    | (n, face) <- zip [0 ..] (groupBy ((==) `on` side) rs)])

-- | What the typed IR holds of it. A word that the IR does not have yet may still have a form in the engine.
canonical :: Ability -> Ability
canonical a = case typed a of { Right (x, e) | null (holes e) -> plain x; _ -> norm a }
