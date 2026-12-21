use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use napi::bindgen_prelude::{spawn, Buffer, PromiseRaw};
use napi::threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode};
use napi::{Env, Error, Result, Status};
use napi_derive::napi;
use serialport_stream::{
    AsyncReadExt, AsyncWriteExt, DataBits, SerialPortReader, SerialPortWriter, SerialportSettings,
    StopBits, TryStreamExt,
};
use tokio::sync::{oneshot, watch, Mutex};

const DEFAULT_READ_LEN: u32 = 256;
const DEFAULT_CLOSE_FLUSH_TIMEOUT_MS: u32 = 1000;
/// Separates `kind`, `errno`, and message in I/O error reasons; `wrapper.js` decodes them.
const IO_ERR_TAG: char = '\u{1}';

#[napi(string_enum = "lowercase")]
pub enum Parity {
    None,
    Odd,
    Even,
}

#[napi(string_enum = "lowercase")]
pub enum FlowControl {
    None,
    Software,
    Hardware,
}

#[napi(string_enum = "lowercase")]
pub enum ClearBuffer {
    Input,
    Output,
    All,
}

#[napi(object)]
pub struct OpenOptions {
    #[napi(ts_type = "5 | 6 | 7 | 8")]
    pub data_bits: Option<u32>,
    #[napi(ts_type = "'none' | 'odd' | 'even'")]
    pub parity: Option<Parity>,
    #[napi(ts_type = "1 | 2")]
    pub stop_bits: Option<u32>,
    #[napi(ts_type = "'none' | 'software' | 'hardware'")]
    pub flow_control: Option<FlowControl>,
    pub dtr_on_open: Option<bool>,
    #[napi(ts_type = "'input' | 'output' | 'all'")]
    pub clear: Option<ClearBuffer>,
    pub exclusive: Option<bool>,
}

fn io_err(e: std::io::Error) -> Error {
    let errno = e.raw_os_error().map(|c| c.to_string()).unwrap_or_default();
    Error::from_reason(format!(
        "{IO_ERR_TAG}{:?}{IO_ERR_TAG}{errno}{IO_ERR_TAG}{e}",
        e.kind()
    ))
}

fn closed_err() -> Error {
    Error::new(Status::Closing, "port closed")
}

fn invalid_arg(reason: impl Into<String>) -> Error {
    Error::new(Status::InvalidArg, reason.into())
}

fn data_listeners_err() -> Error {
    invalid_arg("port has 'data' listeners")
}

fn bits<T: TryFrom<u8>>(value: u32, name: &str) -> Result<T> {
    u8::try_from(value)
        .ok()
        .and_then(|v| T::try_from(v).ok())
        .ok_or_else(|| invalid_arg(format!("invalid {name}: {value}")))
}

/// Opens a serial port, e.g. `open("/dev/ttyUSB0", 115200)` or `open("COM3", 9600, { parity: "even" })`.
#[napi]
pub fn open(path: String, baud_rate: u32, options: Option<OpenOptions>) -> Result<SerialPort> {
    let mut builder = serialport_stream::new(path, baud_rate);
    if let Some(o) = options {
        if let Some(v) = o.data_bits {
            builder = builder.data_bits(bits::<DataBits>(v, "dataBits")?);
        }
        if let Some(v) = o.stop_bits {
            builder = builder.stop_bits(bits::<StopBits>(v, "stopBits")?);
        }
        if let Some(v) = o.parity {
            builder = builder.parity(match v {
                Parity::None => serialport_stream::Parity::None,
                Parity::Odd => serialport_stream::Parity::Odd,
                Parity::Even => serialport_stream::Parity::Even,
            });
        }
        if let Some(v) = o.flow_control {
            builder = builder.flow_control(match v {
                FlowControl::None => serialport_stream::FlowControl::None,
                FlowControl::Software => serialport_stream::FlowControl::Software,
                FlowControl::Hardware => serialport_stream::FlowControl::Hardware,
            });
        }
        if let Some(v) = o.dtr_on_open {
            builder = builder.dtr_on_open(v);
        }
        if let Some(v) = o.clear {
            builder = builder.clear(match v {
                ClearBuffer::Input => serialport_stream::ClearBuffer::Input,
                ClearBuffer::Output => serialport_stream::ClearBuffer::Output,
                ClearBuffer::All => serialport_stream::ClearBuffer::All,
            });
        }
        if let Some(v) = o.exclusive {
            builder = builder.exclusive(v);
        }
    }
    let (reader, writer, settings) = builder.open().map_err(io_err)?.split();
    Ok(SerialPort {
        reader: Arc::new(Mutex::new(Some(reader))),
        writer: Arc::new(Mutex::new(Some(writer))),
        settings: std::sync::Mutex::new(Some(settings)),
        closed: watch::channel(false).0,
        data_started: watch::channel(0).0,
        data_stop: std::sync::Mutex::new(None),
    })
}

/// Native port handle; `wrapper.js` exposes it as an EventEmitter-based `SerialPort`.
#[napi]
pub struct SerialPort {
    reader: Arc<Mutex<Option<SerialPortReader>>>,
    writer: Arc<Mutex<Option<SerialPortWriter>>>,
    settings: std::sync::Mutex<Option<SerialportSettings>>,
    closed: watch::Sender<bool>,
    data_started: watch::Sender<u64>,
    data_stop: std::sync::Mutex<Option<oneshot::Sender<()>>>,
}

impl SerialPort {
    fn data_stop(&self) -> Result<std::sync::MutexGuard<'_, Option<oneshot::Sender<()>>>> {
        self.data_stop
            .lock()
            .map_err(|_| Error::from_reason("data lock poisoned"))
    }

    fn settings(&self) -> Result<std::sync::MutexGuard<'_, Option<SerialportSettings>>> {
        self.settings
            .lock()
            .map_err(|_| Error::from_reason("settings lock poisoned"))
    }

    fn is_data_running(&self) -> Result<bool> {
        Ok(self.data_stop()?.as_ref().is_some_and(|tx| !tx.is_closed()))
    }
}

async fn until_closed<T>(
    mut closed: watch::Receiver<bool>,
    op: impl Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! {
        biased;
        _ = closed.wait_for(|c| *c) => Err(closed_err()),
        r = op => r,
    }
}

#[napi]
impl SerialPort {
    /// Writes all bytes to the port. Call `flush()` to wait until they are transmitted.
    #[napi]
    pub async fn write(&self, data: Buffer) -> Result<()> {
        let writer = self.writer.clone();
        until_closed(self.closed.subscribe(), async move {
            let mut guard = writer.lock().await;
            let w = guard.as_mut().ok_or_else(closed_err)?;
            w.write_all(&data).await.map_err(io_err)
        })
        .await
    }

    /// Waits until all written bytes are transmitted.
    #[napi]
    pub async fn flush(&self) -> Result<()> {
        let writer = self.writer.clone();
        until_closed(self.closed.subscribe(), async move {
            let mut guard = writer.lock().await;
            let w = guard.as_mut().ok_or_else(closed_err)?;
            w.flush().await.map_err(io_err)
        })
        .await
    }

    /// Resolves with the next received bytes, at most `maxLen` (default 256).
    /// Rejects if `startData` is called before bytes arrive.
    #[napi(ts_return_type = "Promise<Buffer>")]
    pub fn read<'env>(
        &self,
        env: &'env Env,
        max_len: Option<u32>,
    ) -> Result<PromiseRaw<'env, Buffer>> {
        if self.is_data_running()? {
            return Err(data_listeners_err());
        }
        let len = max_len.unwrap_or(DEFAULT_READ_LEN);
        if len == 0 {
            return Err(invalid_arg("maxLen must be greater than 0"));
        }
        let reader = self.reader.clone();
        let mut data_started = self.data_started.subscribe();
        env.spawn_future(until_closed(self.closed.subscribe(), async move {
            tokio::select! {
                biased;
                _ = data_started.changed() => Err(data_listeners_err()),
                r = async {
                    let mut guard = reader.lock().await;
                    let r = guard.as_mut().ok_or_else(closed_err)?;
                    let mut buf = vec![0u8; len as usize];
                    let n = r.read(&mut buf).await.map_err(io_err)?;
                    buf.truncate(n);
                    Ok(buf.into())
                } => r,
            }
        }))
    }

    /// Sets the baud rate on the open port; other line settings stay unchanged.
    #[napi]
    pub fn set_baud_rate(&self, baud_rate: u32) -> Result<()> {
        let mut settings = self.settings()?;
        let s = settings.as_mut().ok_or_else(closed_err)?;
        s.set_baudrate(baud_rate).map_err(io_err)
    }

    /// Starts the receive loop, calling `callback(err, data)` per chunk until stopped, closed, or failed.
    /// Pending `read()` calls reject.
    #[napi(ts_args_type = "callback: (err: Error | null, data: Buffer) => void")]
    pub fn start_data(&self, callback: ThreadsafeFunction<Buffer>) -> Result<()> {
        if *self.closed.borrow() {
            return Err(closed_err());
        }
        let mut data_stop = self.data_stop()?;
        if data_stop.as_ref().is_some_and(|tx| !tx.is_closed()) {
            return Err(invalid_arg("receive loop already running"));
        }
        self.data_started.send_modify(|n| *n = n.wrapping_add(1));
        let (stop_tx, mut stop_rx) = oneshot::channel();
        *data_stop = Some(stop_tx);
        let reader = self.reader.clone();
        let mut closed = self.closed.subscribe();
        spawn(async move {
            let mut guard = tokio::select! {
                biased;
                _ = closed.wait_for(|c| *c) => return,
                _ = &mut stop_rx => return,
                guard = reader.lock() => guard,
            };
            let Some(r) = guard.as_mut() else { return };
            loop {
                let item = tokio::select! {
                    biased;
                    _ = closed.wait_for(|c| *c) => return,
                    _ = &mut stop_rx => return,
                    item = r.try_next() => item,
                };
                match item {
                    Ok(Some(data)) => {
                        callback.call(Ok(data.into()), ThreadsafeFunctionCallMode::NonBlocking);
                    }
                    Err(e) => {
                        callback.call(Err(io_err(e)), ThreadsafeFunctionCallMode::NonBlocking);
                        return;
                    }
                    Ok(None) => return,
                }
            }
        });
        Ok(())
    }

    /// Stops the receive loop; unread bytes stay buffered for `read()` or a later `startData`.
    #[napi]
    pub fn stop_data(&self) -> Result<()> {
        if let Some(stop) = self.data_stop()?.take() {
            let _ = stop.send(());
        }
        Ok(())
    }

    /// Rejects pending operations, waits up to `flushTimeoutMs` (default 1000, `0` skips) for written
    /// bytes to be transmitted, then closes the port. Further calls reject with "port closed".
    #[napi]
    pub async fn close(&self, flush_timeout_ms: Option<u32>) -> Result<()> {
        self.closed.send_replace(true);
        self.stop_data()?;
        drop(self.settings()?.take());
        let mut writer = self.writer.lock().await.take();
        let timeout = flush_timeout_ms.unwrap_or(DEFAULT_CLOSE_FLUSH_TIMEOUT_MS);
        if let Some(w) = writer.as_mut().filter(|_| timeout > 0) {
            let _ = tokio::time::timeout(Duration::from_millis(timeout.into()), w.flush()).await;
        }
        let reader = self.reader.lock().await.take();
        tokio::task::spawn_blocking(move || drop((reader, writer)))
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }
}
