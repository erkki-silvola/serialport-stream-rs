# serialport-stream for Node.js

Node.js native addon (napi-rs) for the [`serialport-stream`](../README.md) Rust crate. It works on macOS, Linux, and Windows.

## Build

```bash
npm install
npm run build        # release build, writes serialport-stream-rs.<platform>.node
```

## Usage

```js
const { open } = require('serialport-stream-rs')

const port = open('/dev/ttyUSB0', 115200, { parity: 'none', dataBits: 8 })
await port.write(Buffer.from('PING\r\n'))

const reply = await port.read()          // up to 256 bytes
for await (const chunk of port) {        // or iterate
  console.log(chunk)
}
await port.close()
```

`SerialPort` is an `EventEmitter`. As an alternative to `read()` and `for await`, listen for events:

```js
port.on('data', (data) => console.log(data))
port.on('error', (err) => console.error(err))
port.on('close', () => console.log('closed'))
```

The first `'data'` listener starts the receive loop, and removing the last one stops it. Unread bytes stay buffered. While any `'data'` listener is attached, `read()` rejects, and adding the first listener rejects any pending `read()`. Node's usual rule applies: an `'error'` event with no listener throws.

I/O errors have `kind` (the Rust `std::io::ErrorKind` name, such as `'NotFound'` or `'BrokenPipe'`) and, when the OS reports one, `errno`. Operations rejected by `close()` have `code: 'Closing'`.

## API

| Item | Description |
| --- | --- |
| `open(path, baudRate, options?)` | Opens the port. Options: `dataBits` (5-8), `parity` (`'none'`, `'odd'`, `'even'`), `stopBits` (1, 2), `flowControl` (`'none'`, `'software'`, `'hardware'`), `dtrOnOpen`, `clear` (`'input'`, `'output'`, `'all'`), `exclusive`. Optional `autoReopen` (retry after I/O failure) and `reopenDelayMs` (default 500). |
| `write(data)` | Writes all bytes to the port. Call `flush()` to wait until they are transmitted. With `autoReopen`, a failed write rejects and is not resent after reopening, because part of it may already have been sent. |
| `flush()` | Waits until all written bytes are transmitted. Not retried by `autoReopen`. |
| `read(maxLen?)` | Resolves with the next received bytes. Retried after reopening with `autoReopen`. |
| `setBaudRate(baudRate)` | Changes the baud rate of the open port. Later `autoReopen` attempts use the new rate. |
| `close(flushTimeoutMs?)` | Rejects pending operations with `port closed` (`for await` ends cleanly), waits up to `flushTimeoutMs` (default 1000, `0` skips) for written bytes to be transmitted, releases the port, and emits `'close'`. Bytes still unsent after the timeout are discarded. |
| `'data'` event | Each received chunk, as a `Buffer`. |
| `'error'` event | I/O or reopen failure. With `autoReopen`, emitted only if a listener is attached, and the port keeps retrying until reopened or `close()` is called. |
| `'disconnect'` event | Link lost (`autoReopen` only). |
| `'reconnecting'` event | Between reopen attempts (`autoReopen`). |
| `'reopen'` event | Port opened again after a disconnect. |
| `'close'` event | Emitted once after `close()`; disables auto-reopen. |

## Examples

| Example | Description |
| --- | --- |
| `async_rw.mjs` | Write / read loop, same as the Rust `tokio_async_rw` example |
| `read_stream.mjs` | Prints received chunk sizes from `'data'` events, same as the Rust `tokio_read_stream` example |
| `echo.mjs` | Writes a message and prints everything received |

```bash
node examples/async_rw.mjs /dev/ttyUSB0 115200
node examples/read_stream.mjs /dev/ttyUSB0 115200
node examples/echo.mjs /dev/ttyUSB0 115200 "PING\r\n"
```

Retry after USB disconnect or I/O failure (examples accept `--reopen`):

```bash
node examples/read_stream.mjs /dev/ttyUSB0 115200 --reopen
```

Or in your own code:

```js
const port = open(path, baudRate, { autoReopen: true, reopenDelayMs: 500 })
```

## Publishing

Pushing a `node-v*` tag runs the `Node release` workflow. It builds every target in `package.json` and publishes the per-platform packages from `npm/` plus the main package. The workflow needs an `NPM_TOKEN` repository secret.
