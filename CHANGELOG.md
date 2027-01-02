# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

##### Added

* [`SerialPortStreamBuilder::low_latency`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialPortStreamBuilder.html#method.low_latency) to request minimal receive delay from the driver (`ASYNC_LOW_LATENCY` on Linux, `IOSSDATALAT` on macOS, no effect on Windows).

## [0.5.5] - 2026-12-08

##### Added

* [`SerialPortStreamBuilder::exclusive`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialPortStreamBuilder.html#method.exclusive) to open the port for exclusive access on Unix (`TIOCEXCL` and `flock`).
* Example `tokio_write_cancel` (large write dropped via a zero timeout).

## [0.5.4] - 2026-11-30

##### Added

* Example `smol_async_rw` showing async read and write with the [smol](https://docs.rs/smol) runtime.

##### Fixed

* [`AsyncWrite::poll_flush`](https://docs.rs/futures/latest/futures/io/trait.AsyncWrite.html#tymethod.poll_flush) no longer returns `Pending` without registering a wakeup after a previous `poll_write` returned `Pending`, which could stall a flush.
* Windows: `poll_write` copies the caller's buffer into the in-flight overlapped write, so dropping a pending write future no longer leaves the kernel reading freed memory.

##### Changed

* Windows: a pending write must be re-polled with the same data until it completes; polling with different data after dropping a pending write now panics instead of reporting the earlier write's completion.
* Windows `stream` feature: the receive thread checks for shutdown before each `WaitCommEvent`, so dropping the reader stops the background thread faster.
* Unix: supported targets are Linux (non-PowerPC) and macOS; other Unix targets (BSDs, iOS, Android, Linux PowerPC) now fail to compile with a `compile_error!`.

## [0.5.3] - 2026-11-04

##### Fixed

* Windows: a failed overlapped read (`GetOverlappedResult`) previously surfaced the raw last OS error, which was reported as a timeout error. Read failures are now returned as ErrorKind::Other with a `read failed ...` message that includes the OS error text.

##### Changed

* README and crate docs document macOS write buffering (use `flush` when bytes must be on the wire) and Unix write-half drop behavior (unsent output is discarded on drop).

## [0.5.2] - 2026-11-01

##### Changed

* Windows default (non-`stream`) [`AsyncRead`](https://docs.rs/futures/latest/futures/io/trait.AsyncRead.html): wait for receive data with `WaitCommEvent`, then read from the driver queue instead of overlapped `ReadFile`, avoiding long reads on multi threaded setup.
* [`SerialPortStream::split`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialPortStream.html#method.split) returns `(SerialPortReader, SerialPortWriter, SerialportSettings)`. Line-setting helpers such as [`SerialportSettings::set_baudrate`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialportSettings.html#method.set_baudrate) live on the settings handle so they can be used while read and write halves run concurrently.

##### Breaking

* `SerialPortWriter::set_baudrate` removed; use the [`SerialportSettings`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialportSettings.html) value from `split` instead.

## [0.5.1] - 2026-10-25

##### Fixed

* Windows: crate builds with the `stream` feature enabled.

##### Changed

* README and crate-level docs simplified; `tokio_split_rw` example updated.

## [0.5.0] - 2026-10-23

##### Added

* [`SerialPortStream::split`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialPortStream.html#method.split) returning owned [`SerialPortReader`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialPortReader.html) and [`SerialPortWriter`](https://docs.rs/serialport-stream/latest/serialport_stream/struct.SerialPortWriter.html) for concurrent async read and write; example `tokio_split_rw`.

##### Fixed

* Linux default (non-`stream`) [`AsyncRead`](https://docs.rs/futures/latest/futures/io/trait.AsyncRead.html): `read(2)` returning 0 is reported as disconnect instead of a successful zero-byte read.

## [0.4.0] - 2026-09-14

##### Added

* Optional `stream` Cargo feature: [`Stream`](https://docs.rs/futures/latest/futures/stream/trait.Stream.html), [`TryStreamExt`](https://docs.rs/futures/latest/futures/stream/trait.TryStreamExt.html), and background receive FIFO on Unix and Windows. Examples `read_stream` and `tokio_read_stream` require this feature.

##### Changed

* Default [`AsyncRead`](https://docs.rs/futures/latest/futures/io/trait.AsyncRead.html) polls the port directly (async-io on Unix, overlapped `ReadFile` + thread-pool on Windows) instead of always using a background receive thread.
* Default [`AsyncWrite`](https://docs.rs/futures/latest/futures/io/trait.AsyncWrite.html) uses async-io on Unix and overlapped `WriteFile` + thread-pool  on Windows.
* Unix adds an `async-io` dependency for default read/write paths.

## [0.3.2] - 2026-07-06

##### Added

* `SerialPortStream::set_baudrate` to change the baud rate on an already-open port; other line settings remain unchanged.

##### Changed

* `tracing` is now an optional dependency; enable the `tracing` feature to compile in diagnostic logs.

## [0.3.1] - 2026-06-16

##### Changed

* `AsyncWrite::poll_write` writes directly from the caller's buffer (no intermediate copy). On Unix, the background thread only wakes the task when the port is writable again after `EAGAIN`; on Windows, overlapped `WriteFile` starts during the poll and the thread awaits completion.
* Windows serial handle ownership refactored to RAII (`OwnedHandle` / `Arc`) so drop no longer double-closes handles.

## [0.3.0] - 2026-06-06

##### Fixed

* linux musl build.

## [0.3.0-beta.1] - 2026-06-05

##### Added

* `futures::io::AsyncWrite` with a dedicated background write thread; re-export `AsyncWriteExt`.

##### Changed

* Removed the `serialport` dependency; ports are opened with native POSIX (`termios`) and Win32 (COMM/DCB) APIs.
* Configuration types (`DataBits`, `Parity`, `StopBits`, `FlowControl`, `ClearBuffer`) are defined in this crate.

##### Removed

* `pub use serialport` — import configuration types from `serialport_stream`.
* `SerialPortStream` control-line helpers (`clear`, `set_break`, modem status reads, `bytes_to_read`, etc.). Use `.clear(ClearBuffer)` on the builder before `.open()` to purge buffers at open.

## [0.2.0] - 2026-05-27

##### Added

* `futures::io::AsyncRead` for `SerialPortStream`, sharing the receive thread buffer with `futures::Stream`.
* Re-export `futures::io::AsyncRead` and `AsyncReadExt`.

##### Removed

* Builder `.timeout` on `SerialPortStreamBuilder`; read timeout is no longer configured when opening the port (serialport-rs defaults apply on Unix).
* `std::io::Read` and `std::io::Write` / `flush` on `SerialPortStream`. Incoming data is via `futures::Stream` or `futures::io::AsyncRead` only.

## [0.1.8] - 2026-04-22

##### Added

* `line_settings` module with helpers for mapping data bits, stop bits, parity, and flow control from primitive values.

##### Fixed

* Windows error handling improvements.
* Windows build fix.

## [0.1.7] - 2026-04-06

##### Changed

* serialport-rs 4.9.0.
* Windows serial I/O implementation updated for current serialport and `windows-sys` APIs.

## [0.1.6] - 2025-02-21

##### Changed

* Docs updated.
* Send and Sync impl.

## [0.1.5] - 2025-02-13

##### Changed

* Docs updated.
* serialport-rs 4.7.3, for better dependency graph.

## [0.1.4] - 2025-01-31

##### Changed

* Docs updated.
* Exposed rest of serialport functionality.

## [0.1.3] - 2025-01-23

##### Changed

* Added derive debug.
* Fixed url's.

## [0.1.2] - 2025-01-18

##### Changed

* Updated samples.
* Simplified windows code.

## [0.1.1] - 2025-01-06

##### Fixed

* Fixed error output on windows from comm event.
* Fixed jlinkcdc driver support on windows.

## [0.1.0] - 2025-01-02
