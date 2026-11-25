#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

/// Default hard concurrency ceiling.
pub const DEFAULT_MAX_CONCURRENT: usize = 4;

/// Default bounded queue capacity.
pub const DEFAULT_QUEUE_CAPACITY: usize = 64;

/// Typed error surface for the bounded worker pool.
#[derive(Debug)]
pub enum PoolError {
    InvalidConfig {
        field: &'static str,
        reason: &'static str,
    },
    QueueFull {
        capacity: usize,
    },
    ShuttingDown,
    LockPoisoned {
        component: &'static str,
    },
    WorkerSpawnFailed(io::Error),
    TaskPanicked,
    ResultChannelClosed,
}

impl fmt::Display for PoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig { field, reason } => {
                write!(f, "invalid pool configuration for `{field}`: {reason}")
            }
            Self::QueueFull { capacity } => {
                write!(f, "worker queue is full (capacity: {capacity})")
            }
            Self::ShuttingDown => write!(f, "worker pool is shutting down"),
            Self::LockPoisoned { component } => {
                write!(f, "synchronization lock poisoned in `{component}`")
            }
            Self::WorkerSpawnFailed(err) => write!(f, "failed to spawn worker thread: {err}"),
            Self::TaskPanicked => write!(f, "task panicked during execution"),
            Self::ResultChannelClosed => {
                write!(f, "worker dropped task result channel before completion")
            }
        }
    }
}

impl Error for PoolError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::WorkerSpawnFailed(err) => Some(err),
            _ => None,
        }
    }
}

/// Validated configuration for [`BoundedWorkerPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolConfig {
    max_concurrent: usize,
    queue_capacity: usize,
}

impl PoolConfig {
    /// Builds a validated configuration ensuring non-zero concurrency and queue bounds.
    pub fn validated(max_concurrent: usize, queue_capacity: usize) -> Result<Self, PoolError> {
        if max_concurrent == 0 {
            return Err(PoolError::InvalidConfig {
                field: "max_concurrent",
                reason: "must be at least 1",
            });
        }
        if queue_capacity == 0 {
            return Err(PoolError::InvalidConfig {
                field: "queue_capacity",
                reason: "must be at least 1",
            });
        }
        Ok(Self {
            max_concurrent,
            queue_capacity,
        })
    }

    pub const fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }

    pub const fn queue_capacity(&self) -> usize {
        self.queue_capacity
    }
}

impl Default for PoolConfig {
    fn default() -> Self {
        Self {
            max_concurrent: DEFAULT_MAX_CONCURRENT,
            queue_capacity: DEFAULT_QUEUE_CAPACITY,
        }
    }
}

/// Bounded counting semaphore enforcing an upper limit on concurrent executions.
#[derive(Debug)]
pub struct Semaphore {
    available: Mutex<usize>,
    ready: Condvar,
    max_permits: usize,
}

/// RAII permit guard; automatically releases the permit back to [`Semaphore`] on drop.
#[derive(Debug)]
pub struct SemaphorePermit<'a> {
    semaphore: &'a Semaphore,
}

impl Semaphore {
    /// Creates a semaphore with `max_permits` available permits.
    pub fn new(max_permits: usize) -> Result<Self, PoolError> {
        if max_permits == 0 {
            return Err(PoolError::InvalidConfig {
                field: "max_permits",
                reason: "must be at least 1",
            });
        }
        Ok(Self {
            available: Mutex::new(max_permits),
            ready: Condvar::new(),
            max_permits,
        })
    }

    /// Blocks until a permit is available and returns an RAII guard.
    pub fn acquire(&self) -> Result<SemaphorePermit<'_>, PoolError> {
        let mut guard = self.available.lock().map_err(|_| PoolError::LockPoisoned {
            component: "semaphore",
        })?;
        while *guard == 0 {
            guard = self
                .ready
                .wait(guard)
                .map_err(|_| PoolError::LockPoisoned {
                    component: "semaphore",
                })?;
        }
        *guard -= 1;
        Ok(SemaphorePermit { semaphore: self })
    }

    /// Attempts to acquire a permit without blocking.
    pub fn try_acquire(&self) -> Result<Option<SemaphorePermit<'_>>, PoolError> {
        let mut guard = self.available.lock().map_err(|_| PoolError::LockPoisoned {
            component: "semaphore",
        })?;
        if *guard == 0 {
            return Ok(None);
        }
        *guard -= 1;
        Ok(Some(SemaphorePermit { semaphore: self }))
    }

    /// Returns the number of permits currently unacquired.
    pub fn available_permits(&self) -> Result<usize, PoolError> {
        let guard = self.available.lock().map_err(|_| PoolError::LockPoisoned {
            component: "semaphore",
        })?;
        Ok(*guard)
    }

    pub const fn max_permits(&self) -> usize {
        self.max_permits
    }
}

impl Drop for SemaphorePermit<'_> {
    fn drop(&mut self) {
        // Recover inner state even if poisoned so Drop never panics.
        let mut guard = match self.semaphore.available.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if *guard < self.semaphore.max_permits {
            *guard += 1;
        }
        self.semaphore.ready.notify_one();
    }
}

struct QueueState<T> {
    items: VecDeque<T>,
    capacity: usize,
    closed: bool,
}

struct BoundedQueue<T> {
    state: Mutex<QueueState<T>>,
    not_empty: Condvar,
}

impl<T> BoundedQueue<T> {
    fn new(capacity: usize) -> Self {
        Self {
            state: Mutex::new(QueueState {
                items: VecDeque::with_capacity(capacity),
                capacity,
                closed: false,
            }),
            not_empty: Condvar::new(),
        }
    }

    fn try_push(&self, item: T) -> Result<(), PoolError> {
        let mut guard = self.state.lock().map_err(|_| PoolError::LockPoisoned {
            component: "bounded_queue",
        })?;
        if guard.closed {
            return Err(PoolError::ShuttingDown);
        }
        if guard.items.len() >= guard.capacity {
            return Err(PoolError::QueueFull {
                capacity: guard.capacity,
            });
        }
        guard.items.push_back(item);
        self.not_empty.notify_one();
        Ok(())
    }

    fn pop_blocking(&self) -> Result<Option<T>, PoolError> {
        let mut guard = self.state.lock().map_err(|_| PoolError::LockPoisoned {
            component: "bounded_queue",
        })?;
        loop {
            if let Some(item) = guard.items.pop_front() {
                return Ok(Some(item));
            }
            if guard.closed {
                return Ok(None);
            }
            guard = self
                .not_empty
                .wait(guard)
                .map_err(|_| PoolError::LockPoisoned {
                    component: "bounded_queue",
                })?;
        }
    }

    fn close(&self) -> Result<(), PoolError> {
        let mut guard = self.state.lock().map_err(|_| PoolError::LockPoisoned {
            component: "bounded_queue",
        })?;
        guard.closed = true;
        self.not_empty.notify_all();
        Ok(())
    }

    fn close_best_effort(&self) {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.closed = true;
        self.not_empty.notify_all();
    }
}

type Job = Box<dyn FnOnce() + Send + 'static>;

/// Handle for retrieving the typed outcome of a submitted task.
pub struct TaskHandle<T> {
    receiver: Receiver<Result<T, PoolError>>,
}

impl<T> TaskHandle<T> {
    /// Waits for the task to finish and returns its output or a typed [`PoolError`].
    pub fn join(self) -> Result<T, PoolError> {
        match self.receiver.recv() {
            Ok(outcome) => outcome,
            Err(_) => Err(PoolError::ResultChannelClosed),
        }
    }
}

/// Safe worker pool enforcing a bounded queue and semaphore-gated concurrency ceiling.
pub struct BoundedWorkerPool {
    queue: Arc<BoundedQueue<Job>>,
    semaphore: Arc<Semaphore>,
    workers: Vec<JoinHandle<()>>,
    max_concurrent: usize,
}

impl BoundedWorkerPool {
    /// Spawns a pool configured with `config` (e.g., `PoolConfig::default()` for max 4 tasks).
    pub fn new(config: PoolConfig) -> Result<Self, PoolError> {
        let queue = Arc::new(BoundedQueue::new(config.queue_capacity()));
        let semaphore = Arc::new(Semaphore::new(config.max_concurrent())?);
        let mut workers = Vec::with_capacity(config.max_concurrent());

        for worker_id in 0..config.max_concurrent() {
            let worker_queue = Arc::clone(&queue);
            let worker_semaphore = Arc::clone(&semaphore);
            let handle = thread::Builder::new()
                .name(format!("bounded-worker-{worker_id}"))
                .spawn(move || worker_loop(&worker_queue, &worker_semaphore));

            match handle {
                Ok(join_handle) => workers.push(join_handle),
                Err(io_err) => {
                    queue.close_best_effort();
                    for spawned in workers {
                        let _ = spawned.join();
                    }
                    return Err(PoolError::WorkerSpawnFailed(io_err));
                }
            }
        }

        Ok(Self {
            queue,
            semaphore,
            workers,
            max_concurrent: config.max_concurrent(),
        })
    }

    /// Enqueues a task onto the bounded queue without blocking on saturation.
    pub fn submit<F, T>(&self, task: F) -> Result<TaskHandle<T>, PoolError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let job: Job = Box::new(move || {
            let outcome = match panic::catch_unwind(AssertUnwindSafe(task)) {
                Ok(value) => Ok(value),
                Err(_) => Err(PoolError::TaskPanicked),
            };
            // Receiver may have been dropped by caller; ignore send error cleanly.
            let _ = tx.send(outcome);
        });

        self.queue.try_push(job)?;
        Ok(TaskHandle { receiver: rx })
    }

    /// Returns currently available concurrency permits.
    pub fn available_permits(&self) -> Result<usize, PoolError> {
        self.semaphore.available_permits()
    }

    /// Returns the configured hard concurrency ceiling.
    pub const fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }

    /// Closes intake, drains all queued tasks, and joins every worker thread.
    pub fn shutdown(mut self) -> Result<(), PoolError> {
        self.queue.close()?;
        let mut first_error = None;
        for handle in self.workers.drain(..) {
            if handle.join().is_err() && first_error.is_none() {
                first_error = Some(PoolError::TaskPanicked);
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}

impl Drop for BoundedWorkerPool {
    fn drop(&mut self) {
        self.queue.close_best_effort();
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

fn worker_loop(queue: &BoundedQueue<Job>, semaphore: &Semaphore) {
    while let Ok(Some(job)) = queue.pop_blocking() {
        let Ok(_permit) = semaphore.acquire() else {
            break;
        };
        job();
        // `_permit` drops here, releasing concurrency slot deterministically.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Barrier;
    use std::time::Duration;

    type TestResult = Result<(), Box<dyn Error>>;

    #[test]
    fn rejects_zero_config_bounds() {
        assert!(matches!(
            PoolConfig::validated(0, 8),
            Err(PoolError::InvalidConfig {
                field: "max_concurrent",
                ..
            })
        ));
        assert!(matches!(
            PoolConfig::validated(4, 0),
            Err(PoolError::InvalidConfig {
                field: "queue_capacity",
                ..
            })
        ));
        assert!(matches!(
            Semaphore::new(0),
            Err(PoolError::InvalidConfig {
                field: "max_permits",
                ..
            })
        ));
    }

    #[test]
    fn semaphore_bounds_and_restores_permits() -> TestResult {
        let sem = Semaphore::new(DEFAULT_MAX_CONCURRENT)?;
        assert_eq!(sem.max_permits(), 4);
        assert_eq!(sem.available_permits()?, 4);

        let p1 = sem.try_acquire()?;
        let p2 = sem.try_acquire()?;
        let p3 = sem.try_acquire()?;
        let p4 = sem.try_acquire()?;
        assert!(p1.is_some() && p2.is_some() && p3.is_some() && p4.is_some());
        assert_eq!(sem.available_permits()?, 0);
        assert!(sem.try_acquire()?.is_none());

        drop(p1);
        drop(p2);
        assert_eq!(sem.available_permits()?, 2);
        drop(p3);
        drop(p4);
        assert_eq!(sem.available_permits()?, 4);
        Ok(())
    }

    #[test]
    fn enforces_max_four_concurrent_tasks_under_load() -> TestResult {
        let config = PoolConfig::default();
        assert_eq!(config.max_concurrent(), 4);
        let pool = BoundedWorkerPool::new(config)?;

        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let four_way_sync = Arc::new(Barrier::new(4));

        let mut handles = Vec::with_capacity(24);
        for task_id in 0..24usize {
            let active_ref = Arc::clone(&active);
            let peak_ref = Arc::clone(&peak);
            let barrier_ref = Arc::clone(&four_way_sync);

            let handle = pool.submit(move || {
                let current = active_ref.fetch_add(1, Ordering::SeqCst) + 1;
                peak_ref.fetch_max(current, Ordering::SeqCst);

                if task_id < 4 {
                    // Proves all 4 workers truly run concurrently.
                    barrier_ref.wait();
                } else {
                    thread::sleep(Duration::from_millis(5));
                }

                active_ref.fetch_sub(1, Ordering::SeqCst);
                task_id * 2
            })?;
            handles.push((task_id, handle));
        }

        for (task_id, handle) in handles {
            assert_eq!(handle.join()?, task_id * 2);
        }

        pool.shutdown()?;
        assert_eq!(active.load(Ordering::SeqCst), 0);
        assert_eq!(peak.load(Ordering::SeqCst), 4);
        Ok(())
    }

    #[test]
    fn enforces_bounded_queue_backpressure() -> TestResult {
        struct GateGuard(Arc<(Mutex<bool>, Condvar)>);
        impl Drop for GateGuard {
            fn drop(&mut self) {
                let (lock, cvar) = &*self.0;
                let mut released = match lock.lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                *released = true;
                cvar.notify_all();
            }
        }

        let config = PoolConfig::validated(4, 2)?;
        let pool = BoundedWorkerPool::new(config)?;

        let release_gate = Arc::new((Mutex::new(false), Condvar::new()));
        // Declared after `pool` so Drop releases blocked workers before `pool` joins them.
        let gate_guard = GateGuard(Arc::clone(&release_gate));
        let (started_tx, started_rx) = mpsc::channel();
        let mut handles = Vec::new();

        // Occupy all 4 workers deterministically, one at a time, so queue stays empty.
        for idx in 0..4usize {
            let started = started_tx.clone();
            let gate = Arc::clone(&release_gate);
            handles.push(pool.submit(move || {
                let _ = started.send(());
                let (lock, cvar) = &*gate;
                if let Ok(mut released) = lock.lock() {
                    while !*released {
                        match cvar.wait(released) {
                            Ok(next) => released = next,
                            Err(_) => break,
                        }
                    }
                }
                idx
            })?);
            started_rx
                .recv_timeout(Duration::from_secs(2))
                .map_err(|_| PoolError::ResultChannelClosed)?;
        }

        // Fill the 2-slot bounded queue while all 4 workers are occupied.
        handles.push(pool.submit(|| 100)?);
        handles.push(pool.submit(|| 101)?);

        // Next submission must fail immediately with QueueFull.
        let overflow = pool.submit(|| 999);
        assert!(matches!(overflow, Err(PoolError::QueueFull { capacity: 2 })));

        // Release blocked workers and verify all 6 accepted jobs complete cleanly.
        drop(gate_guard);

        let mut results = Vec::with_capacity(handles.len());
        for handle in handles {
            results.push(handle.join()?);
        }
        assert_eq!(results, vec![0, 1, 2, 3, 100, 101]);

        pool.shutdown()?;
        Ok(())
    }

    #[test]
    fn isolates_task_panic_and_restores_permit() -> TestResult {
        let pool = BoundedWorkerPool::new(PoolConfig::default())?;

        let panicked = pool.submit(|| -> usize {
            std::panic::resume_unwind(Box::new("simulated task failure"));
        })?;
        assert!(matches!(panicked.join(), Err(PoolError::TaskPanicked)));

        // Subsequent tasks continue normally and all 4 permits are available again.
        let healthy = pool.submit(|| 42usize)?;
        assert_eq!(healthy.join()?, 42);
        assert_eq!(pool.available_permits()?, 4);

        pool.shutdown()?;
        Ok(())
    }

    #[test]
    fn rejects_submissions_after_queue_close_and_drains_existing() -> TestResult {
        let queue: BoundedQueue<usize> = BoundedQueue::new(4);
        queue.try_push(10)?;
        queue.try_push(20)?;
        queue.close()?;

        assert!(matches!(queue.try_push(30), Err(PoolError::ShuttingDown)));
        assert_eq!(queue.pop_blocking()?, Some(10));
        assert_eq!(queue.pop_blocking()?, Some(20));
        assert_eq!(queue.pop_blocking()?, None);
        Ok(())
    }
}
