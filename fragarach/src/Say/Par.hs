-- | Evaluate independent pure results on every core (GHC's threaded runtime, +RTS -N). The results are the same values,
-- shared: code that reads them afterwards finds them done, in the order it always had, so the output does not change.
module Par (forceAll) where

import Control.Concurrent (forkFinally, getNumCapabilities, newEmptyMVar, putMVar, takeMVar)
import Control.Exception (evaluate, throwIO)
import Control.Monad (forM, forM_)
import Data.IORef (atomicModifyIORef', newIORef)
import qualified Data.Sequence as Seq
import System.IO (hPutStrLn, stderr)

-- | Evaluate @f x@ for every @x@. @f@ should reach what is costly in @x@ (a count of it is enough). Each core takes the
-- next element when it is done with one, so a few costly elements do not hold one core while the others wait. The list
-- itself must be cheap to walk: if which elements it has depends on the costly part, make the list first and filter
-- after. An exception in any thread is raised again here.
forceAll :: (a -> Int) -> [a] -> IO ()
forceAll f xs = do
  n <- getNumCapabilities
  let items = Seq.fromList xs
  next <- newIORef (0 :: Int)
  let work = do
        i <- atomicModifyIORef' next (\k -> (k + 1, k))
        if i >= Seq.length items then return () else evaluate (f (Seq.index items i)) >> work
  dones <- forM [1 .. n] $ \_ -> do
    v <- newEmptyMVar
    _ <- forkFinally work (putMVar v)
    return v
  forM_ dones $ \v -> takeMVar v >>= either (\e -> hPutStrLn stderr ("forceAll: a worker failed: " ++ show e) >> throwIO e) return
