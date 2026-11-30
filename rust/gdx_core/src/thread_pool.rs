// ---------------------------------------------------------------------------
// Thread pool for async background tasks (shader compilation, resource loading,
// PCK indexing). Uses a fixed-size pool based on CPU core count.
// ---------------------------------------------------------------------------
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

type Job = Box<dyn FnOnce() + Send + 'static>;

struct Worker {
    thread: Option<thread::JoinHandle<()>>,
}

struct ThreadPoolInner {
    queue: VecDeque<Job>,
    shutdown: bool,
}

pub struct ThreadPool {
    inner: Arc<Mutex<ThreadPoolInner>>,
    condvar: Arc<Condvar>,
    workers: Vec<Worker>,
}

impl ThreadPool {
    /// Create a new thread pool with the given number of threads.
    /// If `num_threads` is 0, use the number of logical CPUs.
    pub fn new(num_threads: usize) -> Self {
        let num_threads = if num_threads == 0 {
            thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2)
        } else {
            num_threads
        };

        let inner = Arc::new(Mutex::new(ThreadPoolInner {
            queue: VecDeque::new(),
            shutdown: false,
        }));
        let condvar = Arc::new(Condvar::new());

        let mut workers = Vec::with_capacity(num_threads);
        for _ in 0..num_threads {
            let inner = inner.clone();
            let condvar = condvar.clone();
            let thread = thread::spawn(move || loop {
                let job = {
                    let mut guard = inner.lock().unwrap();
                    while guard.queue.is_empty() && !guard.shutdown {
                        guard = condvar.wait(guard).unwrap();
                    }
                    if guard.shutdown && guard.queue.is_empty() {
                        return;
                    }
                    guard.queue.pop_front()
                };
                if let Some(job) = job {
                    job();
                }
            });
            workers.push(Worker {
                thread: Some(thread),
            });
        }

        ThreadPool {
            inner,
            condvar,
            workers,
        }
    }

    /// Submit a job to the thread pool.
    pub fn execute<F>(&self, job: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let mut guard = self.inner.lock().unwrap();
        guard.queue.push_back(Box::new(job));
        self.condvar.notify_one();
    }

    /// Submit a job and get a handle to wait for its completion.
    pub fn execute_with_handle<F, R>(&self, job: F) -> JobHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        self.execute(move || {
            let result = job();
            let _ = tx.send(result);
        });
        JobHandle { receiver: Some(rx) }
    }

    /// Get the number of worker threads.
    pub fn thread_count(&self) -> usize {
        self.workers.len()
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        {
            let mut guard = self.inner.lock().unwrap();
            guard.shutdown = true;
            self.condvar.notify_all();
        }
        for worker in &mut self.workers {
            if let Some(thread) = worker.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

pub struct JobHandle<R> {
    receiver: Option<std::sync::mpsc::Receiver<R>>,
}

impl<R> JobHandle<R> {
    /// Wait for the job to complete and return its result.
    pub fn join(mut self) -> R {
        self.receiver.take().unwrap().recv().unwrap()
    }

    /// Try to get the result without blocking.
    pub fn try_join(&mut self) -> Option<R> {
        self.receiver.as_ref().and_then(|rx| rx.try_recv().ok())
    }
}

// Global thread pool instance (lazy initialized).
static GLOBAL_POOL: std::sync::OnceLock<ThreadPool> = std::sync::OnceLock::new();

/// Get the global thread pool, creating it on first use with default size.
pub fn global_pool() -> &'static ThreadPool {
    GLOBAL_POOL.get_or_init(|| ThreadPool::new(0))
}

/// Initialize the global thread pool with a specific number of threads.
/// Must be called before any other pool usage.
pub fn init_global_pool(num_threads: usize) {
    let _ = GLOBAL_POOL.set(ThreadPool::new(num_threads));
}

#[cfg(test)]
mod thread_pool_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn pool_executes_jobs() {
        let pool = ThreadPool::new(2);
        let counter = Arc::new(AtomicUsize::new(0));
        let c1 = counter.clone();
        pool.execute(move || {
            c1.fetch_add(1, Ordering::SeqCst);
        });
        let c2 = counter.clone();
        pool.execute(move || {
            c2.fetch_add(1, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(counter.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn job_handle_returns_result() {
        let pool = ThreadPool::new(1);
        let handle = pool.execute_with_handle(|| 42);
        assert_eq!(handle.join(), 42);
    }

    #[test]
    fn global_pool_works() {
        let _ = global_pool().execute_with_handle(|| 1 + 1);
        // Just verify it doesn't panic
    }
}
