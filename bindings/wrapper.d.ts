import { EventEmitter } from 'node:events'
import type { OpenOptions as NativeOpenOptions } from './index'

export type OpenOptions = NativeOpenOptions & {
  /** Retry opening after read/write failures (e.g. USB disconnect). Default `false`. */
  autoReopen?: boolean
  /** Milliseconds between reopen attempts when `autoReopen` is set. Default `500`. */
  reopenDelayMs?: number
}

/** I/O errors carry the Rust `std::io::ErrorKind` name and, when available, the OS error number. */
export interface SerialPortError extends Error {
  /** e.g. `'NotFound'`, `'PermissionDenied'`, `'TimedOut'`, `'BrokenPipe'`. */
  kind?: string
  errno?: number
  /** `'Closing'` after `close()`, `'InvalidArg'` for bad arguments or mixed read APIs. */
  code?: string
}

/** Opens a serial port, e.g. `open('/dev/ttyUSB0', 115200)` or `open('COM3', 9600, { parity: 'even' })`. */
export declare function open(path: string, baudRate: number, options?: OpenOptions | null): SerialPort

/**
 * Open serial port. Receive with `read()` / `for await`, or with `'data'` listeners, not both:
 * `read()` rejects while any `'data'` listener is attached, and adding one rejects pending reads.
 */
export declare class SerialPort extends EventEmitter implements AsyncIterable<Buffer> {
  private constructor()
  /** Writes all bytes to the port. Call `flush()` to wait until they are transmitted. Not retried by `autoReopen`. */
  write(data: Buffer): Promise<void>
  /** Waits until all written bytes are transmitted. Not retried by `autoReopen`. */
  flush(): Promise<void>
  /** Resolves with the next received bytes, at most `maxLen`. */
  read(maxLen?: number | null): Promise<Buffer>
  /** Changes the baud rate; also used for later `autoReopen` attempts. */
  setBaudRate(baudRate: number): void
  /**
   * Rejects pending operations, waits up to `flushTimeoutMs` (default 1000, `0` skips) for written bytes
   * to be transmitted, closes the port, and emits `'close'` once. Disables `autoReopen`.
   */
  close(flushTimeoutMs?: number | null): Promise<void>
  [Symbol.asyncIterator](): AsyncGenerator<Buffer, void, unknown>

  on(event: 'data', listener: (data: Buffer) => void): this
  on(event: 'error', listener: (err: SerialPortError) => void): this
  on(event: 'disconnect', listener: (err: SerialPortError) => void): this
  on(event: 'reconnecting', listener: () => void): this
  on(event: 'reopen', listener: () => void): this
  on(event: 'close', listener: () => void): this
  on(event: string | symbol, listener: (...args: any[]) => void): this
  once(event: 'data', listener: (data: Buffer) => void): this
  once(event: 'error', listener: (err: SerialPortError) => void): this
  once(event: 'disconnect', listener: (err: SerialPortError) => void): this
  once(event: 'reconnecting', listener: () => void): this
  once(event: 'reopen', listener: () => void): this
  once(event: 'close', listener: () => void): this
  once(event: string | symbol, listener: (...args: any[]) => void): this
  off(event: 'data', listener: (data: Buffer) => void): this
  off(event: 'error', listener: (err: SerialPortError) => void): this
  off(event: 'disconnect', listener: (err: SerialPortError) => void): this
  off(event: 'reconnecting', listener: () => void): this
  off(event: 'reopen', listener: () => void): this
  off(event: 'close', listener: () => void): this
  off(event: string | symbol, listener: (...args: any[]) => void): this
}
