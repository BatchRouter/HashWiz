use std::io::{self, Read, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use anyhow::Result;

#[derive(Default)]
pub struct Work(Option<Progress>);

#[derive(Default)]
struct Progress {
    phase: Mutex<(&'static str, Option<usize>)>,
    items: AtomicUsize,
    bytes: AtomicU64,
    cancelled: AtomicBool,
}

#[derive(Debug)]
struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("operation cancelled")
    }
}

impl std::error::Error for Cancelled {}

impl Work {
    #[cfg(any(feature = "desktop", test))]
    pub fn tracked() -> Self {
        Self(Some(Progress::default()))
    }

    pub fn phase(&self, name: &'static str, total: Option<usize>) {
        if let Some(progress) = &self.0 {
            let mut phase = progress.phase.lock().unwrap();
            progress.items.store(0, Ordering::Relaxed);
            progress.bytes.store(0, Ordering::Relaxed);
            *phase = (name, total);
        }
    }

    pub fn advance(&self) {
        if let Some(progress) = &self.0 {
            progress.items.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn read(&self, bytes: u64) {
        if let Some(progress) = &self.0 {
            progress.bytes.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    pub fn check(&self) -> Result<()> {
        self.check_cancelled().map_err(Into::into)
    }

    fn check_cancelled(&self) -> std::result::Result<(), Cancelled> {
        if self.is_cancelled() {
            return Err(Cancelled);
        }
        Ok(())
    }

    pub fn is_cancelled(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|p| p.cancelled.load(Ordering::Relaxed))
    }

    #[cfg(any(feature = "desktop", test))]
    pub fn cancel(&self) {
        if let Some(progress) = &self.0 {
            progress.cancelled.store(true, Ordering::Relaxed);
        }
    }

    #[cfg(feature = "desktop")]
    pub fn snapshot(&self) -> (&'static str, Option<usize>, usize, u64) {
        let progress = self.0.as_ref().expect("desktop work is tracked");
        let (phase, total) = *progress.phase.lock().unwrap();
        (
            phase,
            total,
            progress.items.load(Ordering::Relaxed),
            progress.bytes.load(Ordering::Relaxed),
        )
    }

    pub fn read_through<R: Read>(&self, inner: R) -> impl Read {
        CheckedIo { work: self, inner }
    }

    pub fn write_through<W: Write>(&self, inner: W) -> impl Write {
        CheckedIo { work: self, inner }
    }
}

struct CheckedIo<'a, T> {
    work: &'a Work,
    inner: T,
}

impl<T: Read> Read for CheckedIo<'_, T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.work.check_cancelled().map_err(io::Error::other)?;
        let bytes = self.inner.read(buf)?;
        self.work.read(bytes as u64);
        Ok(bytes)
    }
}

impl<T: Write> Write for CheckedIo<'_, T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.work.check_cancelled().map_err(io::Error::other)?;
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.work.check_cancelled().map_err(io::Error::other)?;
        self.inner.flush()
    }
}
