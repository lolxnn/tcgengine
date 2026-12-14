-- | Writes compiled cards in the engine's card language. Reads build/cards_*.tsv on stdin; the argument is a file with
-- what is printed on each face of each card besides its text. For each card: a line with its id and "ok" or the reason
-- of the refusal, then the card. It converts the canonical form, as `ir engine` does from a file.
module Convert (main) where

import Data.List (nub)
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
  [f] <- getArgs
  hs_ <- headers <$> readFile f
  rows <- map row . lines <$> getContents
  mapM_ (one hs_) (cards rows)
  where
    one hs_ (rs, fs) = case M.lookup oid hs_ of
      _ | any (not . null . snd) fs -> say "not compiled"
      Nothing -> say "no header"
      Just (lay, hs) -> case convert oid lay [(h, M.findWithDefault [] (show n) texts) | (n, h) <- zip [0 :: Int ..] hs] of
        Right x -> say "ok" >> putStrLn (render x)
        Left m -> say m
      where
        oid = card (head rs)
        say m = putStrLn (">> " ++ oid ++ "\t" ++ m)
        -- a face without text has no rows
        texts = M.fromList (zip (nub (map side rs)) (apart (map (map canonical . fst) fs)))

-- | What the typed IR holds of it. A word that the IR does not have yet may still have a form in the engine.
canonical :: Ability -> Ability
canonical a = case typed a of { Right (x, e) | null (holes e) -> plain x; _ -> norm a }
