# bounded-worker

Zero-dependency, memory-safe bounded worker pool for Rust.

Enforces a strict concurrency ceiling (default: **4 concurrent tasks**) using an explicit
RAII counting semaphore paired with a bounded FIFO work queue. No `unsafe`, no panics in
production paths, every fallible operation returns `Result<T, PoolError>`.

## Features

- `#![forbid(unsafe_code)]` at crate root
- `Semaphore` / `SemaphorePermit` — bounded counting semaphore with RAII release
- `BoundedQueue` — capped FIFO with immediate `QueueFull` backpressure
- `BoundedWorkerPool` — `submit`, `available_permits`, `max_concurrent`, `shutdown`
- `TaskHandle<T>` — typed join for submitted task results
- Panic isolation via `std::panic::catch_unwind` — a panicking task surfaces `TaskPanicked`
  and releases its permit without killing the worker thread
- Graceful shutdown drains queued work and joins all worker threads

## Usage

```rust
use bounded_worker::{BoundedWorkerPool, PoolConfig};

let config = PoolConfig::validated(4, 64)?;
let pool = BoundedWorkerPool::new(config)?;

let handle = pool.submit(|| 40 + 2)?;
assert_eq!(handle.join()?, 42);

pool.shutdown()?;
```

## Testing

```sh
cargo test -p bounded-worker
cargo clippy -p bounded-worker --all-targets -- -D warnings
```
