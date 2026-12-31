//! The diagnostic log (`maple.log` beside the thumbnail cache). UI and render code only
//! queue a line; one background thread writes them, so a slow or full disk never stalls
//! a frame. A burst past the queue drops lines and says how many when writing resumes.
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
        OnceLock,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const QUEUE: usize = 256;
const SHUTDOWN_DRAIN: Duration = Duration::from_millis(250);

enum Record {
    Line(String),
    Flush(SyncSender<()>),
}

struct Log {
    path: PathBuf,
    queue: SyncSender<Record>,
    dropped: AtomicUsize,
}

static LOG: OnceLock<Log> = OnceLock::new();

fn stamp() -> String {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}", elapsed.as_secs(), elapsed.subsec_millis())
}

fn append(path: &Path, line: &str) {
    let _ = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(format!("{line}\n").as_bytes()));
}

fn write_lines(path: PathBuf, records: Receiver<Record>) {
    for record in records {
        match record {
            Record::Line(line) => append(&path, &line),
            Record::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

/// Starts the writer once; later calls and a missing folder leave logging to stderr only.
pub fn start(folder: Option<PathBuf>) {
    let Some(folder) = folder else {
        return;
    };
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let (queue, records) = mpsc::sync_channel(QUEUE);
    let path = folder.join("maple.log");
    let writer_path = path.clone();
    let spawned = std::thread::Builder::new()
        .name("maple-log".into())
        .spawn(move || write_lines(writer_path, records));
    if spawned.is_ok() {
        let _ = LOG.set(Log {
            path,
            queue,
            dropped: AtomicUsize::new(0),
        });
    }
}

fn enqueue(log: &Log, line: String) -> bool {
    match log.queue.try_send(Record::Line(line)) {
        Ok(()) => true,
        Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
            log.dropped.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}

pub fn log(message: impl AsRef<str>) {
    let line = format!("{} {}", stamp(), message.as_ref());
    eprintln!("maple-desktop: {}", message.as_ref());
    let Some(log) = LOG.get() else {
        return;
    };
    let dropped = log.dropped.swap(0, Ordering::Relaxed);
    if dropped > 0 && !enqueue(log, format!("{} dropped {dropped} log lines", stamp())) {
        log.dropped.fetch_add(dropped, Ordering::Relaxed);
    }
    enqueue(log, line);
}

/// Waits at most 250 ms for queued lines, so a stuck disk never holds up quitting.
pub fn flush() {
    let Some(log) = LOG.get() else {
        return;
    };
    let (done, finished) = mpsc::sync_channel(1);
    if log.queue.try_send(Record::Flush(done)).is_ok() {
        let _ = finished.recv_timeout(SHUTDOWN_DRAIN);
    }
}

/// Writes on the calling thread after the queued lines, for a process that may be about to end.
pub(crate) fn log_now(message: &str) {
    flush();
    if let Some(log) = LOG.get() {
        append(&log.path, &format!("{} {message}", stamp()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_counts_drops_instead_of_blocking() {
        let (queue, records) = mpsc::sync_channel(1);
        let log = Log {
            path: PathBuf::new(),
            queue,
            dropped: AtomicUsize::new(0),
        };
        assert!(enqueue(&log, "one".into()));
        assert!(!enqueue(&log, "two".into()));
        assert!(!enqueue(&log, "three".into()));
        assert_eq!(log.dropped.load(Ordering::Relaxed), 2);
        drop(records);
    }

    #[test]
    fn the_writer_appends_lines_in_order_and_answers_a_flush() {
        let folder = std::env::temp_dir().join(format!("maple-desktop-log-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("maple.log");
        let (queue, records) = mpsc::sync_channel(QUEUE);
        let writer = {
            let path = path.clone();
            std::thread::spawn(move || write_lines(path, records))
        };
        queue.send(Record::Line("first".into())).unwrap();
        queue.send(Record::Line("second".into())).unwrap();
        let (done, finished) = mpsc::sync_channel(1);
        queue.send(Record::Flush(done)).unwrap();
        finished.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first\nsecond\n");
        drop(queue);
        writer.join().unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }
}
