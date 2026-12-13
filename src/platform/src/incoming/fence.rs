//! What one read of a mailbox may take from the network (spec 178). The IMAP
//! client keeps reading a reply until it is whole, however long the server
//! says it is, so a server that says a message is small and sends a large one
//! would fill the memory. The fence counts every byte the socket gives: so
//! many for this step, so many for the whole read, and then the socket ends.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, ready};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// The bytes still allowed: for the step under way, and for the whole read.
#[derive(Debug)]
pub(super) struct Fence {
    step: AtomicUsize,
    total: AtomicUsize,
    cut: AtomicBool,
}

impl Fence {
    pub(super) fn new(total: usize, first_step: usize) -> Arc<Self> {
        Arc::new(Self {
            step: AtomicUsize::new(first_step),
            total: AtomicUsize::new(total),
            cut: AtomicBool::new(false),
        })
    }

    /// The next step may take this many bytes, and no more.
    pub(super) fn step(&self, most: usize) {
        self.step.store(most, Ordering::SeqCst);
    }

    /// Whether the server sent more than was allowed, and the socket ended.
    pub(super) fn was_cut(&self) -> bool {
        self.cut.load(Ordering::SeqCst)
    }

    fn left(&self) -> usize {
        self.step
            .load(Ordering::SeqCst)
            .min(self.total.load(Ordering::SeqCst))
    }

    /// One socket reads, one step at a time, so a load and a store are enough.
    fn took(&self, read: usize) {
        for left in [&self.step, &self.total] {
            let was = left.load(Ordering::SeqCst);
            left.store(was.saturating_sub(read), Ordering::SeqCst);
        }
    }
}

/// A socket behind a fence.
#[derive(Debug)]
pub(super) struct Fenced<S> {
    inner: S,
    fence: Arc<Fence>,
}

impl<S> Fenced<S> {
    pub(super) fn new(inner: S, fence: Arc<Fence>) -> Self {
        Self { inner, fence }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Fenced<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let left = self.fence.left();
        if left == 0 {
            self.fence.cut.store(true, Ordering::SeqCst);
            return Poll::Ready(Err(io::Error::other(
                "the mailbox sent more than one read may take",
            )));
        }
        // Never more than is left: the bytes past the fence are not read.
        let mut chunk = [0_u8; 8192];
        let most = left.min(buf.remaining()).min(chunk.len());
        let mut small = ReadBuf::new(&mut chunk[..most]);
        ready!(Pin::new(&mut self.inner).poll_read(cx, &mut small))?;
        let read = small.filled().len();
        buf.put_slice(small.filled());
        self.fence.took(read);
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Fenced<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[tokio::test]
    async fn a_fenced_socket_gives_what_is_allowed_and_then_ends() {
        let fence = Fence::new(10, 6);
        let mut fenced = Fenced::new(&[7_u8; 20][..], Arc::clone(&fence));
        let mut got = Vec::new();
        let ended = fenced
            .read_to_end(&mut got)
            .await
            .expect_err("past the step");
        assert_eq!(ended.kind(), io::ErrorKind::Other);
        assert_eq!(got.len(), 6);
        assert!(fence.was_cut());

        fence.step(100);
        let mut rest = Vec::new();
        assert!(fenced.read_to_end(&mut rest).await.is_err());
        assert_eq!(rest.len(), 4, "the whole read allows ten");
    }
}
