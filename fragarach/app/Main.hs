-- | The one fragarach binary: `fragarach COMMAND ARGS...`. Each command is what was its own executable, run with the
-- arguments that follow it (arch: fragarach.layout).
module Main (main) where

import Data.List (intercalate)
import System.Environment (getArgs, withArgs)
import System.Exit (ExitCode (..), exitWith)
import System.IO (hPutStrLn, stderr)
import qualified Census
import qualified Compile
import qualified Convert
import qualified IrFile
import qualified Passes
import qualified Resolve
import qualified Say
import qualified Types

commands :: [(String, IO ())]
commands =
  [ ("passes", Passes.main), ("resolve", Resolve.main), ("compile", Compile.main), ("convert", Convert.main)
  , ("census", Census.main), ("say", Say.main), ("types", Types.main), ("ir", IrFile.main) ]

main :: IO ()
main = do
  args <- getArgs
  case args of
    c : rest | Just run <- lookup c commands -> withArgs rest run
    _ -> do
      hPutStrLn stderr ("usage: fragarach " ++ intercalate " | " (map fst commands) ++ " ARGS...")
      exitWith (ExitFailure 2)
